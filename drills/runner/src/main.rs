//! The drill runner: a development binary that reads the scenario
//! files under `drills/scenarios/` and drives niwa through them.
//!
//! It is not a cargo test target. `replay <file>` and `--world real`
//! do not fit a test harness's arguments, and `make check` must stay
//! fast, so the scenarios run beside the shell drill instead.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand, ValueEnum};

use contract::Contracts;
use machine::World;
use real::Tier;

mod calls;
mod churn;
mod contract;
mod dialect;
mod doctor;
mod execute;
mod generate;
mod guard;
mod harvest;
mod hosted;
mod images;
mod inventory;
mod laws;
mod luau;
mod machine;
mod matrix;
mod probe;
mod real;
mod release;
mod report;
mod retire;
mod scenario;
mod shell;
mod spawn;
mod transport;
mod vm;

/// The repository root, fixed at compile time so the runner finds the
/// scenarios from any working directory.
const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Runs niwa's drill scenarios.
#[derive(Parser)]
#[command(name = "drills", about)]
struct Cli {
    #[command(subcommand)]
    verb: Verb,
}

#[derive(Subcommand)]
enum Verb {
    /// Run every scenario whose id contains the filter
    Run(Asked),
    /// Print the jobs a set of scenarios becomes, for a workflow to
    /// expand
    Matrix {
        /// The tier the jobs are for. There is one: the hosted
        /// runners. The machine under the desk runs its scenarios in
        /// one place, so it needs no matrix and is not a tier here.
        #[arg(long = "for", value_parser = ["runner"])]
        tier: String,
        /// Read a generated batch instead of the written scenarios
        #[arg(long)]
        generated: bool,
        /// Which batch to read; without one, the batch generated last
        #[arg(long)]
        seed: Option<String>,
    },
    /// Run one scenario file by path
    Replay {
        /// Path to a scenario file
        file: PathBuf,
        /// The machine the scenario runs against
        #[arg(long, value_enum, default_value_t = World::Stub)]
        world: World,
        /// Keep the machine even when the scenario passes (real world only)
        #[arg(long)]
        keep: bool,
    },
    /// Write a batch of scenario files from a seed, and run nothing
    Generate {
        /// The word the batch is drawn from. There is no default and
        /// no clock: a batch nobody can name again is a batch nobody
        /// can reproduce.
        #[arg(long)]
        seed: String,
        /// How many cases to write
        #[arg(long, default_value_t = BATCH)]
        count: usize,
        /// Where they land; without one they land under
        /// target/drills/generated/<seed>
        #[arg(long)]
        into: Option<PathBuf>,
    },
    /// Run the shell drill with the shim in place, and propose
    /// contract entries from what niwa asked for
    Harvest {
        /// Where the summary and the proposals are written
        into: Option<PathBuf>,
        /// Answer only whether a contract holds every shape harvest
        /// saw, and write nothing
        #[arg(long)]
        check: bool,
    },
    /// Read this computer, and say whether a real-world run could
    /// mean anything on it
    Doctor {
        /// Print the stamp one derived image's recipe has to leave
        /// inside the guest, and make no other check
        #[arg(long, value_name = "STATE")]
        stamp: Option<String>,
        /// Boot the witness again rather than reading the cached one
        #[arg(long)]
        fresh: bool,
        /// Delete every clone an earlier run left standing
        #[arg(long)]
        reap: bool,
        /// Harvest what one base state's image moves on its own, and
        /// make no other check
        #[arg(long, value_name = "STATE")]
        churn: Option<String>,
        /// Harvest against no frozen list at all, so the window is
        /// read again from nothing
        #[arg(long)]
        unseeded: bool,
        /// Fill the window with the catalog, rather than leaving the
        /// machine alone
        #[arg(long)]
        busy: bool,
    },
    /// Report which of a shell drill's checks the scenarios have
    /// taken over
    Retire {
        /// A drill's two digits
        drill: Option<String>,
        /// Every drill in the tree
        #[arg(long)]
        all: bool,
    },
}

/// What a run was asked for on the command line.
#[derive(clap::Args)]
struct Asked {
    /// Part of a scenario id; without one every scenario runs
    filter: Option<String>,
    /// The machine the scenarios run against
    #[arg(long, value_enum, default_value_t = World::Stub)]
    world: World,
    /// How many guests may run at once in the real world
    #[arg(long, default_value_t = vm::drive::PERMITS)]
    vms: usize,
    /// Keep every failed machine, not only the first
    #[arg(long)]
    keep: bool,
    /// Print the citations as a document another tool reads
    #[arg(long, value_enum)]
    citations: Option<Citations>,
    /// Run a generated batch instead of the written scenarios
    #[arg(long)]
    generated: bool,
    /// Which batch to run; without one, the batch generated last
    #[arg(long)]
    seed: Option<String>,
    /// Run the cases on the machine this job holds, rather than on
    /// a clone of a pinned image
    #[arg(long)]
    runner: bool,
    /// Which runner's cases to run, as `drills matrix` names it
    #[arg(long)]
    label: Option<String>,
    /// Which of that runner's slots this job is
    #[arg(long, default_value_t = 0)]
    slot: usize,
    /// How many slots that runner has
    #[arg(long, default_value_t = 1)]
    slots: usize,
    /// Start no case once the run has been going this many minutes
    #[arg(long, value_name = "MINUTES")]
    deadline: Option<u64>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Citations {
    Json,
}

impl Asked {
    /// The refusals a run is read for, and then the run.
    ///
    /// They are all here rather than spread through what follows,
    /// because every one of them is about the command line and none
    /// of them is about a scenario: a person who asked for something
    /// that cannot be done hears it before anything is discovered,
    /// built or booted.
    fn walk(self) -> ExitCode {
        if self.filter.is_some() && self.citations.is_some() {
            refuse_filtered_citations();
            return ExitCode::FAILURE;
        }
        if self.generated && self.citations.is_some() {
            refuse_generated_citations();
            return ExitCode::FAILURE;
        }
        if self.seed.is_some() && !self.generated {
            refuse_a_seed_without_a_batch();
            return ExitCode::FAILURE;
        }
        if self.runner && self.world == World::Stub {
            refuse_a_runner_in_the_stub_world();
            return ExitCode::FAILURE;
        }
        if !self.runner && (self.label.is_some() || self.deadline.is_some()) {
            refuse_a_batch_outside_the_batch_tier();
            return ExitCode::FAILURE;
        }
        if self.slots == 0 || self.slot >= self.slots {
            refuse_a_slot_that_is_in_no_run(self.slot, self.slots);
            return ExitCode::FAILURE;
        }
        let from = if self.generated {
            batch(self.seed.as_deref())
        } else {
            Ok(Path::new(REPO).join("drills/scenarios"))
        };
        let taken = from
            .and_then(|from| discover(&from, self.filter.as_deref()))
            .and_then(|scenarios| {
                self.label.as_deref().map_or_else(
                    || Ok(scenarios.clone()),
                    |label| slotted(&scenarios, label, self.slot, self.slots),
                )
            });
        match taken {
            // A filtered run judges some of the scenarios, and a
            // citation block from it would be a claim about all of
            // them. A generated run prints none either: what a batch
            // reads is a bug hunt, never evidence.
            Ok(scenarios) => run(
                &scenarios,
                !self.generated && self.filter.is_none(),
                self.citations,
                self.deadline.map(Duration::from_mins),
                &real::Tier {
                    world: self.world,
                    vms: self.vms,
                    keep: self.keep,
                    runner: self.runner,
                    label: self.label.clone(),
                    slot: self.slot,
                },
                // A run owns its ledger and starts it fresh.
                true,
            ),
            Err(refusal) => {
                eprintln!("{refusal}");
                ExitCode::FAILURE
            }
        }
    }
}

fn main() -> ExitCode {
    match Cli::parse().verb {
        Verb::Run(asked) => asked.walk(),
        Verb::Matrix {
            // `--for` takes only `runner`, which clap enforces.
            tier: _,
            generated,
            seed,
        } => matrix(generated, seed.as_deref()),
        Verb::Replay { file, world, keep } => run(
            &[file],
            false,
            None,
            None,
            &real::Tier {
                world,
                vms: vm::drive::PERMITS,
                keep,
                // A replay is one scenario a person is reading, and
                // the machine it runs on is named the same way every
                // other run names it.
                runner: false,
                label: None,
                slot: 0,
            },
            // A replay re-judges one scenario inside a run that already
            // happened, so it leaves that run's ledger where it stands.
            false,
        ),
        Verb::Generate { seed, count, into } => generate(&seed, count, into.as_deref()),
        Verb::Harvest { into, check } => harvest(into.as_deref(), check),
        Verb::Doctor {
            stamp,
            fresh,
            reap,
            churn,
            unseeded,
            busy,
        } => doctor::verb(
            Path::new(REPO),
            &doctor::Asked {
                stamp,
                fresh,
                reap,
                churn,
                unseeded,
                busy,
            },
        ),
        Verb::Retire { drill, all } => retire(drill.as_deref(), all),
    }
}

/// How many cases a batch holds when nobody says. It is what the
/// gate's own frozen batch holds, which is what a person checking the
/// generator by hand wants to see.
const BATCH: usize = 8;

/// The directory one generated batch lives in.
///
/// Without a seed it is the batch written last. A person who has just
/// generated one and wants to run it should not have to retype the
/// word, and a person who names the seed gets that batch whatever has
/// been written since.
fn batch(seed: Option<&str>) -> Result<PathBuf, String> {
    let under = Path::new(REPO).join("target/drills/generated");
    if let Some(seed) = seed {
        if let Some(refusal) = generate::unusable(seed) {
            return Err(unbatched(&refusal));
        }
        let named = generate::directory(Path::new(REPO), seed);
        if !named.is_dir() {
            return Err(unbatched(&format!("no batch is written under \"{seed}\"")));
        }
        return Ok(named);
    }
    let listed = std::fs::read_dir(&under).map_err(|error| {
        unbatched(&format!(
            "{} could not be read: {error}",
            shown(&under).display()
        ))
    })?;
    listed
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            let when = entry.metadata().and_then(|held| held.modified()).ok()?;
            Some((when, entry.path()))
        })
        .max_by_key(|(when, _)| *when)
        .map(|(_, path)| path)
        .ok_or_else(|| unbatched("no batch has been generated yet"))
}

fn unbatched(detail: &str) -> String {
    report::refusal(
        "finding the generated batch to run",
        detail,
        &format!(
            "run {} generate --seed <word>, then run the batch",
            report::DRILLS
        ),
    )
}

/// Print the jobs a set of scenarios becomes.
///
/// It reads the files and writes JSON, and it runs nothing. The
/// workflow expands what it prints, so which case goes where is
/// decided here and never in YAML.
fn matrix(generated: bool, seed: Option<&str>) -> ExitCode {
    let from = if generated {
        batch(seed)
    } else {
        Ok(Path::new(REPO).join("drills/scenarios"))
    };
    let jobs = from
        .and_then(|from| discover(&from, None))
        .and_then(|scenarios| needing(&scenarios))
        .and_then(|held| matrix::jobs(&held))
        .and_then(|jobs| {
            serde_json::to_string(&jobs)
                .map_err(|error| format!("the jobs did not render: {error}"))
        });
    match jobs {
        Ok(rendered) => {
            println!("{rendered}");
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!("{refusal}");
            ExitCode::FAILURE
        }
    }
}

/// Every scenario and what it needs of its machine, in id order.
fn needing(scenarios: &[PathBuf]) -> Result<Vec<(String, Vec<matrix::Need>)>, String> {
    scenarios
        .iter()
        .map(|path| {
            scenario::load(path)
                .map(|scenario| (scenario.id, scenario.needs))
                .map_err(|detail| {
                    report::refusal(
                        "reading what the scenarios need",
                        &detail,
                        "fix that scenario, then ask for the jobs again",
                    )
                })
        })
        .collect()
}

/// The files one job's slot runs, out of the ones discovered.
///
/// The matrix put them there and this reads the same answer, so a job
/// runs the cases the matrix said it would even though the workflow
/// passes it a label and a number rather than a list of names.
fn slotted(
    scenarios: &[PathBuf],
    label: &str,
    slot: usize,
    slots: usize,
) -> Result<Vec<PathBuf>, String> {
    let taken = matrix::slotted(&needing(scenarios)?, label, slot, slots);
    Ok(scenarios
        .iter()
        .filter(|path| taken.contains(&named(path)))
        .cloned()
        .collect())
}

/// A scenario's id, which is the stem of its file.
fn named(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Write a batch and say where it went. Nothing is run: a generated
/// case is a file, and `drills run --generated` is what runs it.
fn generate(seed: &str, count: usize, into: Option<&Path>) -> ExitCode {
    let named = into.is_some();
    let into = into.map_or_else(
        || generate::directory(Path::new(REPO), seed),
        Path::to_path_buf,
    );
    match generate::write(seed, count, &into, named) {
        Ok(written) => {
            println!(
                "{} case{} · seed \"{seed}\" · generator {} · {}",
                written.len(),
                if written.len() == 1 { "" } else { "s" },
                generate::VERSION,
                shown(&into).display()
            );
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!(
                "{}",
                report::refused(
                    "generating a batch of cases",
                    &refusal,
                    &format!("run {} generate --seed <word> again", report::DRILLS),
                    "nothing was written",
                )
            );
            ExitCode::FAILURE
        }
    }
}

/// `drills retire 14` reads one drill; `drills retire --all` reads
/// every drill in the tree. Which of the two it is has to be said:
/// this is a gate, and a gate that quietly covered less than the
/// reader thought is worse than no gate.
fn retire(drill: Option<&str>, all: bool) -> ExitCode {
    if drill.is_some() == all {
        eprintln!(
            "{}",
            report::refusal(
                "surveying the shell drills",
                "a retirement survey covers one drill or all of them, and this named neither",
                &format!(
                    "run {DRILLS} retire <NN>, or {DRILLS} retire --all",
                    DRILLS = report::DRILLS
                ),
            )
        );
        return ExitCode::FAILURE;
    }
    let root = Path::new(REPO);
    let surveyed = discover(&root.join("drills/scenarios"), None)
        .and_then(|scenarios| retire::claimed(&scenarios))
        .and_then(|(claims, excuses)| {
            retire::drills(&root.join("drills"))
                .map(|drills| retire::survey(&drills, &claims, &excuses, drill))
        });
    match surveyed {
        Ok((report, green)) => {
            print!("{report}");
            if green {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(refusal) => {
            eprintln!(
                "{}",
                report::refusal(
                    "surveying the shell drills",
                    &refusal,
                    &format!("fix that, then run {} retire again", report::DRILLS),
                )
            );
            ExitCode::FAILURE
        }
    }
}

/// The binary under test and the contracts every verb runs against,
/// or the refusal that says which one is missing.
pub(crate) fn equipment() -> Result<(PathBuf, Contracts), String> {
    let niwa = binary();
    if !niwa.exists() {
        return Err(without_binary(&niwa));
    }
    // The shim is built by the same `cargo build` as the binary under
    // test, so it sits beside it wherever that was put.
    let shim = niwa.with_file_name("niwa-drill-shim");
    if !shim.exists() {
        return Err(without_shim(&shim));
    }
    Contracts::load(&Path::new(REPO).join("drills/contracts"), shim)
        .map(|contracts| (niwa, contracts))
        .map_err(|detail| report::uncompiled(&detail))
}

fn harvest(into: Option<&Path>, check: bool) -> ExitCode {
    let into = match (into, check) {
        (Some(into), false) => into,
        // A check writes nothing, so it needs nowhere to write it.
        (None, true) => Path::new(""),
        _ => {
            eprintln!(
                "{}",
                report::refusal(
                    "harvesting the drills",
                    "a harvest writes its proposals into a directory, and a --check writes nothing",
                    &format!(
                        "run {DRILLS} harvest <dir>, or {DRILLS} harvest --check",
                        DRILLS = report::DRILLS
                    ),
                )
            );
            return ExitCode::FAILURE;
        }
    };
    let (niwa, contracts) = match equipment() {
        Ok(held) => held,
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::FAILURE;
        }
    };
    match harvest::run(into, &niwa, &contracts, check) {
        Ok(()) => ExitCode::SUCCESS,
        Err(refusal) => {
            eprintln!("{refusal}");
            ExitCode::FAILURE
        }
    }
}

fn run(
    scenarios: &[PathBuf],
    whole: bool,
    citations: Option<Citations>,
    deadline: Option<Duration>,
    tier: &Tier,
    fresh: bool,
) -> ExitCode {
    let (niwa, contracts) = match equipment() {
        Ok(held) => held,
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::FAILURE;
        }
    };
    let tier = match real::Run::open(tier, &niwa, fresh) {
        Ok(tier) => tier,
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::FAILURE;
        }
    };
    // A run asked for a document puts its own lines aside, so stdout
    // holds the document and nothing else.
    let aside = citations.is_some();
    // Each scenario owns a thread, so one machine's slow command
    // never waits on another's, and a panicking assertion takes down
    // its own scenario instead of the run.
    let mut failed = 0usize;
    let started = Instant::now();
    let judged = |path: &Path| {
        let started = Instant::now();
        (one(path, &niwa, &contracts, &tier), started.elapsed())
    };
    let verdicts = if tier.sequential() {
        // The cases of a slot share one machine, so they run one
        // after another, and the clock is read between them: a case
        // started past the deadline would run its whole length past
        // it. Each still owns a thread, so a panicking assertion
        // takes down its own case.
        scenarios
            .iter()
            .map(|path| {
                if deadline.is_some_and(|deadline| started.elapsed() > deadline) {
                    let id = named(path);
                    // The ledger says so too. A case missing from it
                    // reads the same as a case nobody generated, and
                    // the night counts what it did not reach.
                    tier.unstarted(&id);
                    return Ok((Answered::Unstarted { id }, Duration::ZERO));
                }
                std::thread::scope(|scope| scope.spawn(|| judged(path)).join())
            })
            .collect::<Vec<_>>()
    } else {
        std::thread::scope(|scope| {
            // Every scenario starts before any of them is waited on.
            let mut workers = Vec::new();
            for path in scenarios {
                workers.push(scope.spawn(|| judged(path)));
            }
            workers
                .into_iter()
                .map(std::thread::ScopedJoinHandle::join)
                .collect::<Vec<_>>()
        })
    };
    let wall = started.elapsed();
    // Which scenarios answered for each row, for the citation block.
    let mut cited: std::collections::BTreeMap<&str, (&str, Vec<String>)> =
        std::collections::BTreeMap::new();
    // What each scenario said of itself, for the document another
    // tool reads.
    let mut green: Vec<Green> = Vec::new();
    let mut counted = Counted::default();
    for (path, verdict) in scenarios.iter().zip(verdicts) {
        told(
            aside,
            path,
            verdict,
            &tier,
            &mut counted,
            &mut cited,
            &mut green,
        );
    }
    say(aside, &counted.line(scenarios.len(), wall));
    failed += counted.failed;
    if failed > 0 {
        return ExitCode::FAILURE;
    }
    match citations {
        Some(Citations::Json) => match document(scenarios, &green) {
            Ok(rendered) => println!("{rendered}"),
            Err(refusal) => {
                eprintln!(
                    "{}",
                    report::refusal(
                        "rendering the citations",
                        &refusal,
                        &format!("run {} run again without --citations", report::DRILLS),
                    )
                );
                return ExitCode::FAILURE;
            }
        },
        // A run where nothing was judged cites nothing. The block is
        // a claim about the suite, and a suite that all skipped made
        // none.
        None if whole && !green.is_empty() => print!("{}", block(&cited)),
        None => {}
    }
    ExitCode::SUCCESS
}

/// Everything the claims matrix's own checker needs, in one document:
/// what each scenario cites for itself, what the laws read on its
/// machine, what it took over from a shell drill and what it left
/// behind, and the checks every drill still in the tree makes.
///
/// Its two halves are read from two places. The declared half, every
/// scenario's `cites`, `retires` and `residue`, is read statically
/// from the file, so it is whole no matter which world ran: the 17
/// real-world scenarios a stub run skips still land here with their
/// citations, and a matrix row that names one resolves. The dynamic
/// half, the `rows` the laws read on the machine, only a real run
/// knows, so a skipped scenario carries an empty list until its world
/// runs. A run reaches this only with nothing failed, so every
/// discovered scenario is either green or skipped, never red.
fn document(discovered: &[PathBuf], green: &[Green]) -> Result<String, String> {
    let drills = retire::drills(&Path::new(REPO).join("drills"))?;
    // The rows the laws read, per scenario that ran. A scenario the
    // world skipped is absent, and its rows render empty.
    let rows_of: std::collections::BTreeMap<&str, Vec<&str>> = green
        .iter()
        .map(|answered| {
            let mut rows: Vec<&str> = answered
                .judged
                .iter()
                .flat_map(|judged| &judged.laws)
                .flat_map(|(_, rows)| rows.iter().copied())
                .collect();
            rows.sort_unstable();
            rows.dedup();
            (answered.id.as_str(), rows)
        })
        .collect();
    let loaded: Vec<scenario::Scenario> = discovered
        .iter()
        .map(|path| {
            scenario::load(path).map_err(|detail| format!("{}: {detail}", shown(path).display()))
        })
        .collect::<Result<_, _>>()?;
    let scenarios: Vec<serde_json::Value> = loaded
        .iter()
        .map(|scenario| {
            serde_json::json!({
                "id": scenario.id,
                "cites": scenario.cites,
                "rows": rows_of.get(scenario.id.as_str()).cloned().unwrap_or_default(),
                "retires": scenario.retires,
            })
        })
        .collect();
    let residue: Vec<serde_json::Value> = loaded
        .iter()
        .flat_map(|scenario| {
            scenario.residue.iter().map(|residue| {
                serde_json::json!({
                    "scenario": scenario.id,
                    "check": residue.check,
                    "rows": residue.rows,
                    "why": residue.why,
                })
            })
        })
        .collect();
    let checks: serde_json::Map<String, serde_json::Value> = drills
        .iter()
        .map(|drill| (drill.number.clone(), serde_json::json!(drill.checks)))
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "scenarios": scenarios,
        "residue": residue,
        "drills": checks,
    }))
    .map_err(|error| format!("the citations did not render: {error}"))
}

/// What a run came to, as its last line counts it.
#[derive(Default)]
struct Counted {
    failed: usize,
    /// Scenarios that belong to the other world.
    skipped: usize,
    /// Cases the deadline stopped before they started.
    unstarted: usize,
    /// Scenarios a second machine passed.
    retried: usize,
    /// Scenarios a second machine failed too. They cost a guest and
    /// the minutes it took, and a run that spent them says so.
    spent: usize,
}

impl Counted {
    /// The last line a run prints.
    ///
    /// The counts that are nought are left off: a stub run has no
    /// skips and no second machines, and a line naming both would say
    /// nothing every time it was read. A run where either happened
    /// says so, because an empty green must never pass for a full one.
    fn line(&self, scenarios: usize, wall: Duration) -> String {
        use std::fmt::Write as _;
        let mut also = String::new();
        if self.skipped > 0 {
            let _ = write!(also, " · {} skipped", self.skipped);
        }
        if self.unstarted > 0 {
            let _ = write!(
                also,
                " · {} not started before the deadline",
                self.unstarted
            );
        }
        if self.retried > 0 {
            let _ = write!(also, " · {} passed on a second machine", self.retried);
        }
        if self.spent > 0 {
            let _ = write!(also, " · {} failed on a second machine too", self.spent);
        }
        format!(
            "{scenarios} scenario{} · {} failed{also} · {}",
            if scenarios == 1 { "" } else { "s" },
            self.failed,
            spelled(wall)
        )
    }
}

/// One scenario's verdict, on the screen and in the counts.
fn told<'a>(
    aside: bool,
    path: &Path,
    verdict: std::thread::Result<(Answered, Duration)>,
    tier: &real::Run,
    counted: &mut Counted,
    cited: &mut std::collections::BTreeMap<&'a str, (&'a str, Vec<String>)>,
    green: &mut Vec<Green>,
) {
    match verdict {
        Ok((Answered::Skipped { id, why }, _)) => {
            counted.skipped += 1;
            say(aside, &format!("⊘ {id} · {why}"));
        }
        Ok((Answered::Unstarted { id }, _)) => {
            counted.unstarted += 1;
            say(
                aside,
                &format!("⊘ {id} · the deadline passed before this case started"),
            );
        }
        // The laws that judged the machine are named on the green
        // line: a scenario nothing judged would read the same as one
        // every law held for.
        Ok((Answered::Green(answered), elapsed)) => {
            say(
                aside,
                &format!(
                    "✓ {} · {} · {}",
                    answered.id,
                    spelled(elapsed),
                    judges(&answered.judged)
                ),
            );
            // A pass on a second attempt is a pass, and it is not the
            // same pass. A person reading the line has to see that the
            // first attempt said something else.
            if let Some(line) = tier.again(answered.retried) {
                counted.retried += 1;
                say(aside, line);
            }
            for (law, rows) in answered.judged.iter().flat_map(|judged| &judged.laws) {
                for row in *rows {
                    let scenarios = &mut cited.entry(row).or_insert((law.id, Vec::new())).1;
                    // Two machines of one scenario can read the same
                    // row, and the scenario answers for it once.
                    if !scenarios.contains(&answered.id) {
                        scenarios.push(answered.id.clone());
                    }
                }
            }
            green.push(answered);
        }
        Ok((Answered::Red { report, again }, _)) => {
            say(aside, &report);
            counted.failed += 1;
            if let Some(line) = tier.again(again) {
                counted.spent += 1;
                say(aside, line);
            }
        }
        Err(_) => {
            say(
                aside,
                &report::refused(
                    &format!("{} · it stopped on the panic above", shown(path).display()),
                    "the scenario made no report of its own",
                    "read the panic, then run that one scenario again",
                    "the machine it ran on went away with the thread",
                ),
            );
            counted.failed += 1;
        }
    }
}

/// The laws that judged a scenario, as its green line names them. A
/// scenario on machines it named names the laws machine by machine,
/// because a law that held on one machine said nothing about another.
fn judges(judged: &[execute::Judged]) -> String {
    judged
        .iter()
        .map(|judged| {
            let laws = judged.laws.iter().map(|(law, _)| law.id);
            judged
                .machine
                .iter()
                .map(String::as_str)
                .chain(laws)
                .collect::<Vec<&str>>()
                .join(" ")
        })
        .collect::<Vec<String>>()
        .join(" · ")
}

/// One line of a run's own report, on the screen or out of the way.
fn say(aside: bool, line: &str) {
    if aside {
        eprintln!("{line}");
    } else {
        println!("{line}");
    }
}

/// The lines the claims matrix takes, one per row: the row, the law
/// that read it, and every scenario that answered for it.
///
/// A row a law is bound to but read nothing of is not here. L1 cites
/// C01-01 and never C05-30, because the marker lives in the carved
/// journal and no law reads it, and a matrix row that named these
/// scenarios would be claiming something nothing tried. A scenario
/// that declares a `once` cites C05-30 in its own header.
///
/// It is printed only after a whole green run. The tokens are a claim
/// about the suite, and half a suite cannot make one.
fn block(cited: &std::collections::BTreeMap<&str, (&str, Vec<String>)>) -> String {
    use std::fmt::Write as _;
    let mut rendered = "\nmatrix-ready citations\n".to_string();
    for (row, (law, judged)) in cited {
        let mut judged: Vec<String> = judged.iter().map(|id| format!("drill:{id}")).collect();
        judged.sort();
        let _ = writeln!(rendered, "  {row} · {law} · {}", judged.join(", "));
    }
    rendered
}

/// What one scenario came to, as the run's own report reads it.
enum Answered {
    Green(Green),
    /// The scenario belongs to the other world.
    Skipped {
        id: String,
        why: String,
    },
    /// The run's deadline passed before this case started. It is not
    /// a skip and it is not a red: nothing was proved and nothing was
    /// disproved, and the run says how many it left.
    Unstarted {
        id: String,
    },
    Red {
        report: String,
        /// Whether a second guest was spent on it.
        again: real::Again,
    },
}

/// One scenario that got through: which laws read it and what they
/// read on the machine it left. What the file itself declares, its
/// cites, retires and residue, the document reads statically from the
/// file, so it is not carried here.
struct Green {
    id: String,
    judged: Vec<execute::Judged>,
    /// Whether a second attempt is what judged it, and what that
    /// attempt cost.
    retried: real::Again,
}

/// One scenario, from file to verdict.
fn one(path: &Path, niwa: &Path, contracts: &Contracts, tier: &real::Run) -> Answered {
    let named = shown(path);
    let scenario = match scenario::load(path) {
        Ok(scenario) => scenario,
        Err(detail) => {
            return Answered::Red {
                report: report::unreadable(&named, &detail),
                again: real::Again::None,
            };
        }
    };
    if let Some(why) = tier.elsewhere(&scenario) {
        return Answered::Skipped {
            id: scenario.id,
            why,
        };
    }
    let (verdict, again) = tier.judge(&scenario, &named, niwa, contracts);
    match verdict {
        execute::Verdict::Green(judged) => Answered::Green(Green {
            id: scenario.id,
            judged,
            retried: again,
        }),
        execute::Verdict::Red(red) => Answered::Red {
            report: red.rendered,
            again,
        },
    }
}

/// What a scenario cost, to a tenth of a second. This tier is
/// budgeted in tens of seconds, so anything finer is noise.
fn spelled(elapsed: Duration) -> String {
    format!("{:.1}s", elapsed.as_secs_f64())
}

/// The path a report names. A discovered scenario hangs off a
/// compile-time root, and that root spelled out in full is no command
/// anybody wants to read or retype.
fn shown(path: &Path) -> PathBuf {
    path.strip_prefix(REPO).unwrap_or(path).to_path_buf()
}

/// The binary the scenarios drive. `make drills` names one; a person
/// running a scenario by hand gets this checkout's own debug build,
/// which is what the command a failure prints depends on.
fn binary() -> PathBuf {
    std::env::var_os("NIWA_BIN")
        .map_or_else(|| Path::new(REPO).join("target/debug/niwa"), PathBuf::from)
}

/// Every scenario file whose id holds the filter, in id order.
///
/// A directory the runner cannot read and a filter that matches no id
/// are both refusals. Either one would otherwise report a green run
/// of nothing at all, which is the one verdict a gate must never give
/// by accident.
fn discover(directory: &Path, filter: Option<&str>) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(directory).map_err(|error| {
        report::refusal(
            "finding the scenarios",
            &format!("{} could not be read: {error}", shown(directory).display()),
            "run the drills from a checkout that still holds that directory",
        )
    })?;
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "luau")
        })
        .filter(|path| {
            filter.is_none_or(|filter| {
                path.file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().contains(filter))
            })
        })
        .collect();
    found.sort();
    if let Some(filter) = filter
        && found.is_empty()
    {
        return Err(report::refusal(
            &format!("finding the scenarios whose id holds \"{filter}\""),
            "no scenario id holds it",
            "run the same command without the filter to see every scenario",
        ));
    }
    Ok(found)
}

/// The runner drives a binary somebody built; it never builds one.
///
/// The check is here rather than left to the terminal, which reports
/// a missing binary as an aborted fork inside the transcript.
///
/// Where the drills look is said on the second line rather than a
/// line of its own: the four questions are answered in order, and
/// nothing stands between two of them.
fn without_binary(niwa: &Path) -> String {
    report::refusal(
        "running the drills",
        &format!(
            "there is no binary at {}, which is where the drills look unless NIWA_BIN says otherwise",
            niwa.display()
        ),
        "build it with cargo build, or run make drills, which builds it first",
    )
}

/// Every tool a drill machine offers is a symlink to the shim, so
/// without it the machine has no tools at all.
fn without_shim(shim: &Path) -> String {
    report::refusal(
        "running the drills",
        &format!(
            "there is no shim at {}, and every tool on a drill machine is a symlink to it",
            shim.display()
        ),
        "build it with cargo build, or run make drills, which builds it first",
    )
}

/// A generated case cites nothing, and a document made from a batch
/// would claim evidence that lives in `target/` under a seed that
/// rotates. A case that finds a real failure is copied into
/// drills/scenarios and given its cites by hand; that copy is the
/// evidence, and the batch is the hunt.
fn refuse_generated_citations() {
    eprintln!(
        "{}",
        report::refusal(
            "rendering the citations",
            "a generated case cites nothing, so a batch has no citations to render",
            &format!(
                "run {} run --citations json over the written scenarios",
                report::DRILLS
            ),
        )
    );
}

/// The batch tier runs the real world on the machine the job holds.
/// A stub scenario builds a directory and throws it away, and it needs
/// nothing marked to do that.
fn refuse_a_runner_in_the_stub_world() {
    eprintln!(
        "{}",
        report::refusal(
            "running the scenarios",
            "--runner runs the real world on the machine this job holds, and this run is the stub world",
            &format!(
                "run {} run --world real --runner, or drop --runner",
                report::DRILLS
            ),
        )
    );
}

/// A label and a deadline are what a job's own batch is told, and a
/// run that is not one has neither a runner to name nor a clock to
/// stop starting cases at.
fn refuse_a_batch_outside_the_batch_tier() {
    eprintln!(
        "{}",
        report::refusal(
            "running the scenarios",
            "--label and --deadline are what one job's batch is told, and this run is not on a runner",
            &format!(
                "run {} run --world real --runner, or drop them",
                report::DRILLS
            ),
        )
    );
}

/// A slot is one of a runner's own, counted from nought. A run told a
/// slot outside its runner's would take no case at all and report a
/// green of nothing, which is the one verdict a gate must never give
/// by accident.
fn refuse_a_slot_that_is_in_no_run(slot: usize, slots: usize) {
    let happened = if slots == 0 {
        "this run holds no slots at all, and every case of a batch is in one".to_string()
    } else {
        format!(
            "this is slot {slot} of {slots}, and the slots are numbered 0 to {}",
            slots - 1
        )
    };
    eprintln!(
        "{}",
        report::refusal(
            "running the scenarios",
            &happened,
            &format!(
                "run {DRILLS} run with --slots at the number {DRILLS} matrix gave, and --slot inside it",
                DRILLS = report::DRILLS
            ),
        )
    );
}

/// A seed names a batch, and only a run of a batch has one.
fn refuse_a_seed_without_a_batch() {
    eprintln!(
        "{}",
        report::refusal(
            "running the scenarios",
            "a seed names a generated batch, and this run is of the written scenarios",
            &format!(
                "run {} run --generated --seed <word>, or drop the seed",
                report::DRILLS
            ),
        )
    );
}

/// The document claims something about the whole suite, so a filter
/// and the document are never asked for together.
fn refuse_filtered_citations() {
    eprintln!(
        "{}",
        report::refusal(
            "rendering the citations",
            "a filtered run judges some of the scenarios, and a citation block from it would be a claim about all of them",
            &format!("run {} run --citations json with no filter", report::DRILLS),
        )
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn scenarios() -> PathBuf {
        Path::new(REPO).join("drills/scenarios")
    }

    #[test]
    fn a_directory_that_cannot_be_read_is_a_refusal() {
        let elsewhere = tempfile::tempdir().unwrap();
        let refused = discover(&elsewhere.path().join("gone"), None)
            .err()
            .unwrap();
        assert!(refused.contains("could not be read"), "{refused}");
        assert!(refused.contains("nothing was touched"), "{refused}");
    }

    /// A seed names a directory, so a seed the generator would not
    /// write under is a seed no batch can be found under either.
    #[test]
    fn a_batch_under_a_seed_nobody_could_retype_is_a_refusal() {
        let refused = batch(Some("../elsewhere")).err().unwrap();
        assert!(refused.contains("finding the generated batch"), "{refused}");
        assert!(refused.contains("nothing was touched"), "{refused}");
    }

    #[test]
    fn a_batch_nobody_generated_is_a_refusal() {
        let refused = batch(Some("no-batch-was-ever-written-under-this"))
            .err()
            .unwrap();
        assert!(refused.contains("no batch is written under"), "{refused}");
    }

    #[test]
    fn a_filter_that_selects_nothing_is_a_refusal() {
        let refused = discover(&scenarios(), Some("no-scenario-holds-this"))
            .err()
            .unwrap();
        assert!(refused.contains("no scenario id holds it"), "{refused}");
    }

    #[test]
    fn without_a_filter_every_scenario_is_found() {
        assert!(!discover(&scenarios(), None).unwrap().is_empty());
    }

    /// The block a person pastes into the claims matrix. One line per
    /// row, and a row is cited by the scenarios that answered for it
    /// and by no others: L4 read C07-01 on both machines below and
    /// C07-05 only on the one that ran a plan before an apply.
    /// Gate one. The citations document is read by the matrix's
    /// checker, which resolves every `drill:<id>` a row cites against
    /// the scenarios named here. A stub run judges some scenarios and
    /// skips the 17 that need a real machine, and a document naming
    /// only the ones that ran would flag every row citing a skipped one
    /// as a scenario that never ran. So the declared half is written
    /// statically from every file, whatever world ran: this builds the
    /// document with nothing green and asserts it still names every
    /// discovered scenario, each with the dynamic half, the rows a law
    /// read, left empty.
    ///
    /// Building it loads every written scenario, so this also holds the
    /// whole corpus to the parse: a scenario whose `cites` are not
    /// shaped like a matrix row is refused by `names_a_row` at load,
    /// and the document never renders.
    #[test]
    fn the_citations_document_names_every_discovered_scenario() {
        let discovered = discover(&scenarios(), None).unwrap();
        let rendered = document(&discovered, &[]).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&rendered).unwrap();
        let emitted = parsed["scenarios"].as_array().unwrap();
        let ids: std::collections::BTreeSet<&str> = emitted
            .iter()
            .map(|scenario| scenario["id"].as_str().unwrap())
            .collect();
        let discovered_ids: std::collections::BTreeSet<String> =
            discovered.iter().map(|path| named(path)).collect();
        assert_eq!(
            ids,
            discovered_ids.iter().map(String::as_str).collect(),
            "the document names a different set than the files discovered"
        );
        for scenario in emitted {
            assert!(
                scenario["rows"].as_array().unwrap().is_empty(),
                "{} carries laws-read rows from a run that did not happen",
                scenario["id"]
            );
        }
    }

    #[test]
    fn the_citation_block_names_the_scenarios_each_row_was_read_on() {
        let mut cited = std::collections::BTreeMap::new();
        cited.insert(
            "C03-04",
            ("L3", vec!["second".to_string(), "first".to_string()]),
        );
        cited.insert(
            "C07-01",
            ("L4", vec!["first".to_string(), "second".to_string()]),
        );
        cited.insert("C07-05", ("L4", vec!["second".to_string()]));
        assert_eq!(
            block(&cited),
            "\nmatrix-ready citations\n  \
             C03-04 · L3 · drill:first, drill:second\n  \
             C07-01 · L4 · drill:first, drill:second\n  \
             C07-05 · L4 · drill:second\n"
        );
    }
}
