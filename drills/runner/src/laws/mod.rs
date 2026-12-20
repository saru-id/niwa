//! The laws: what must hold on a machine after a scenario's last
//! step, whatever that scenario was about.
//!
//! A scenario asserts what it came to assert. A law asserts what
//! every machine owes, and each law is bound to the claims matrix
//! rows it comes from. The rows' own words are the boundary: a law
//! that asked for more than its rows say would fail a niwa that is
//! behaving as designed, so every carve-out here cites the row that
//! allows it.
//!
//! The pass runs only after a scenario whose every step passed. A
//! scenario that failed already has its report.

pub mod carve;
pub mod snapshot;

use crate::machine::Machine;
use crate::probe::Mark;
use crate::report::Trouble;
use crate::scenario::Step;
use crate::spawn;

/// One law, and the rows that bound it.
pub struct Law {
    /// The name a green line and a verdict spell.
    pub id: &'static str,
    /// What the law says, in the words the report uses.
    pub title: &'static str,
    /// The claims matrix rows this law is judged against. A law is
    /// never stricter than what these rows say. What one run of it
    /// actually read is the judgment's own rows, which are these or
    /// fewer.
    pub rows: &'static [&'static str],
}

/// L1 · applying twice changes almost nothing.
///
/// C01-01: "Applying an already-applied config changes almost nothing
/// (idempotence)".
///
/// C05-30: "`niwa.once` runs exactly once, keeps the marker in the
/// journal, is irreversible".
///
/// "Almost" is the carve-outs: the journal the marker lives in, the
/// archives, the rest of niwa's per-machine state, and the stamp.
///
/// A config may declare a `niwa.run` or a `niwa.once`, and this law
/// carves out neither. A once's marker is its guard, so a correct niwa
/// never runs a once body twice, and the marker lives in the journal,
/// which is already carved. A run is another matter. It runs again on
/// every apply while its guard stays open: `unless = false`,
/// `only_if = true`, or a `creates` path the command never makes
/// (`src/exec.rs`). If such a run moves the machine, this law reads
/// the second apply as a change and goes red. A scenario that declares
/// one keeps its two applies apart with a step of its own, or does not
/// declare it.
///
/// C05-30 bounds that carve-out and is read by nothing here. A
/// judgment cites C01-01 alone. A scenario that declares a once cites
/// C05-30 by its own assertions: the marker in the journal, and a log
/// the body appends to, counted by hand after the second apply.
///
/// A second apply told to overwrite is not read at all. `--force`
/// overwrites what the apply before it protected, and a protected
/// file is a file the machine does not match, so the pair starts from
/// a machine that was never converged and C01-01's premise is a
/// converged machine. The test is syntactic: the flag on the second
/// apply's own command line, never what the first one left. A pair
/// this law passes over is a pair no verdict of it covers, and the
/// absent line says so.
const IDEMPOTENT: Law = Law {
    id: "L1",
    title: "applying twice changes almost nothing",
    rows: &["C01-01", "C05-30"],
};

/// L2 · undo restores what it claims.
///
/// C09-03: "`undo` reverses the most recent apply in reverse order,
/// plan-then-confirm shape".
///
/// C09-05: "run/once are irreversible and undo names exactly what it
/// cannot take back".
///
/// The machine after the undo is the machine before the apply the
/// undo reversed, outside the carve-outs: the journal keeps its
/// entries (C09-03), the archived bytes stay archived (C09-01), the
/// history still browses them (C09-06), the stamp stays (C10-06), and
/// the versions mise downloaded stay on disk (C09-04, and the
/// asymmetry `src/mise.rs` documents). The download is the one
/// carve-out no other law shares, because the undo is the only verb
/// it is about.
///
/// C09-05 is read by nothing here, and a judgment cites C09-03 alone.
/// What a `run` or a `once` did outlives the undo, as C09-05 says it
/// must, and this law would read it as left over. A scenario that
/// declares one puts a step of its own between the apply and the undo,
/// so this law does not pair them. Nothing checks that it does. A
/// scenario that leaves the step out can go red here, never falsely
/// green.
/// It cites C09-05 by its own assertions: the undo's screen naming
/// what it cannot take back, and what the body wrote still standing.
const RESTORED: Law = Law {
    id: "L2",
    title: "undo restores what it claims",
    rows: &["C09-03", "C09-05"],
};

/// L3 · niwa's reading agrees with what is on disk.
///
/// C03-04: "After apply, all three states agree; `--verify` proves it
/// by re-reading".
///
/// The law reads the injected `plan --json` and holds only the items
/// whose identity is a file or a link: a package's presence is the
/// package manager's own ledger, and the contracts own that. It does
/// not ask that a finished machine plan clean. A partly applied run
/// leaves legitimate pending work, and a walk a person skipped a step
/// in is a decision, so "apply then plan exits 0" would be stricter
/// than the row.
const READING: Law = Law {
    id: "L3",
    title: "niwa's reading agrees with what is on disk",
    rows: &["C03-04"],
};

/// L4 · the plan predicts what apply then does.
///
/// C07-01: "Apply is plan → confirm → execute; effects fully
/// suppressed in the plan pass".
///
/// C07-05: "Predictions past the first change are approximate and the
/// plan marks where prediction begins".
///
/// The first half is the injected plan itself: it lays no effect, so
/// what it changed outside niwa's own bookkeeping is nothing. The
/// second half reads a plan the scenario ran and the apply that
/// followed it: a plan that found work pending is followed by an
/// apply that moves the machine, and a plan that found none by one
/// that does not. Nothing is claimed per item. The row says the
/// prediction past the first change is approximate, and a law may be
/// weaker than its row but never stricter.
///
/// The two halves are cited apart. Every machine with a binary left
/// on it reads C07-01; C07-05 is read only where a plan and the
/// apply after it actually stood adjacent in the steps.
const PREDICTION: Law = Law {
    id: "L4",
    title: "the plan predicts what apply then does",
    rows: &["C07-01", "C07-05"],
};

/// L5 · doctor ends clean.
///
/// C09-19: "`doctor` checks watcher, journal schema, archives,
/// secrets, lockfile agreement; `--deep` the expensive versions".
///
/// `--deep` is not injected: the row names it separately, and the
/// expensive checks are a different claim. A machine with no watcher
/// is doctor's note, not its failure, so a scenario that never ran
/// `niwa init` still ends healthy.
///
/// The boundary is exit 0, which is the row's own text. Every
/// scenario heals its world before its last step, so a doctor that
/// refuses the ending machine is a niwa that broke and not a scenario
/// that meant it. A scenario that means to end on a machine doctor
/// calls sick has no way to say so, and would have to be given one.
const HEALTH: Law = Law {
    id: "L5",
    title: "doctor ends clean",
    rows: &["C09-19"],
};

/// L6 · uninstall leaves nothing beyond the documented survivors.
///
/// C11-04: "`uninstall` removes binary, watcher, completions; leaves
/// the machine; keeps journal unless `--purge`".
///
/// C13-02: "`uninstall` removes exactly what was installed".
///
/// Completions are not read: none exist at this version, which is the
/// row's own deviation. What the machine gained while the scenario
/// ran is held to being there afterwards, which is the second row
/// read from the other side: what was not installed is not removed.
const UNINSTALLED: Law = Law {
    id: "L6",
    title: "uninstall leaves nothing beyond the documented survivors",
    rows: &["C11-04", "C13-02"],
};

/// Every law, in the order the spec names them.
pub const ALL: [&Law; 6] = [
    &IDEMPOTENT,
    &RESTORED,
    &READING,
    &PREDICTION,
    &HEALTH,
    &UNINSTALLED,
];

/// What one law made of one machine.
pub enum Verdict {
    /// The law applied, and the machine held it.
    Held,
    /// The law's precondition is absent, named here.
    NotApplicable(String),
    /// What the machine did that the law forbids.
    Violated(String),
}

/// One law's verdict, and the rows this run read to reach it.
///
/// A row is cited by a run that read it and by no other. A law's own
/// `rows` are its binding, which is what a verdict line prints; these
/// are what one machine answered for, which is what the claims matrix
/// takes.
pub struct Judgment {
    pub verdict: Verdict,
    pub rows: &'static [&'static str],
}

impl Judgment {
    /// A law whose precondition is absent read no row at all.
    const fn absent(why: String) -> Self {
        Self {
            verdict: Verdict::NotApplicable(why),
            rows: &[],
        }
    }

    const fn read(verdict: Verdict, rows: &'static [&'static str]) -> Self {
        Self { verdict, rows }
    }
}

/// A law that judged a machine, and the rows that judgment read.
pub type Cited = (&'static Law, &'static [&'static str]);

/// What the law pass made of one machine.
pub struct Verdicts {
    /// One judgment per law, in the table's own order.
    pub laws: Vec<(&'static Law, Judgment)>,
    /// The machine after each injected verb, in the order the pass
    /// ran them. A law the injected verbs violated is answered by the
    /// diff each one made.
    pub injected: Vec<(&'static str, Mark)>,
}

/// One injected verb: what it exited with, what it printed, and the
/// machine it left behind.
///
/// How long one may take is the machine's own number, in
/// `machine.rs`: an injected verb is a verb, and a verb on a guest
/// walks a real home over a connection.
struct Injected {
    code: i32,
    text: String,
    after: Mark,
}

/// Run the injected verbs on the finished machine and judge every
/// law against what they show.
///
/// The step counter is wound back to zero first, so no `during =
/// step(n)` binding can match: an injected verb meets a healed world,
/// never a wounded one, and no wound of a killed run is armed against
/// it. The calls it makes land in the ledger at step zero, where no
/// scenario's own query can see them.
///
/// `screens` is what each step printed, one entry per step, holding
/// nothing where the step printed nothing. L4 reads the screens the
/// plan steps left.
///
/// `elsewhere` names the steps, by number, that ran on another machine
/// of the scenario. The walk reads everything under this machine's
/// root again after each of them, and fails the step when anything
/// there moved while it ran. So by here this machine read the same
/// before and after each one. A change made and undone inside such a
/// step is the one thing those two readings cannot show. No law reads
/// one as this machine's verb, and two verbs it stands between are
/// still adjacent. `marks`
/// still holds one reading per step: a step elsewhere reads as this
/// machine standing still.
pub fn judge(
    machine: &Machine,
    steps: &[Step],
    elsewhere: &[usize],
    marks: &[Mark],
    screens: &[Option<String>],
) -> Result<Verdicts, Trouble> {
    let last = marks.last().ok_or_else(|| {
        Trouble::plain(
            "the machine was never read".to_string(),
            "a mark is taken before the first step".to_string(),
        )
    })?;
    machine
        .at_step(0, None, false)
        .map_err(|happened| Trouble::plain(happened, "the laws meet a healed world".to_string()))?;
    // A scenario that uninstalled niwa left no binary to ask. The
    // laws that read an injected verb say so, rather than reporting a
    // machine that could not answer.
    let injected = if machine.has_niwa() {
        Some((
            inject(machine, &["plan", "--json"])?,
            inject(machine, &["doctor"])?,
        ))
    } else {
        None
    };
    let gone = || Judgment::absent("niwa is no longer on the machine".to_string());
    // One judgment per law, in the table's own order.
    let judgments = [
        idempotent(steps, elsewhere, marks),
        restored(steps, elsewhere, marks),
        injected
            .as_ref()
            .map_or_else(gone, |(plan, _)| reading(plan, last)),
        prediction(
            steps,
            elsewhere,
            marks,
            screens,
            last,
            injected.as_ref().map(|(plan, _)| plan),
        ),
        injected
            .as_ref()
            .map_or_else(gone, |(plan, doctor)| health(plan, doctor)),
        uninstalled(steps, elsewhere, marks),
    ];
    Ok(Verdicts {
        laws: ALL.into_iter().zip(judgments).collect(),
        injected: injected.map_or_else(Vec::new, |(plan, doctor)| {
            vec![
                ("niwa plan --json", plan.after),
                ("niwa doctor", doctor.after),
            ]
        }),
    })
}

/// L1. The second of two applies standing adjacent changed nothing
/// outside the carve-outs.
fn idempotent(steps: &[Step], elsewhere: &[usize], marks: &[Mark]) -> Judgment {
    let pairs = pairs(steps, elsewhere, applied, unforced);
    if pairs.is_empty() {
        return Judgment::absent(
            "no two applies of one config stand adjacent in the steps, outside a second apply told to overwrite".to_string(),
        );
    }
    let mut moved = Vec::new();
    for (_, second) in pairs {
        let Some(changes) = between(marks, second) else {
            continue;
        };
        if !changes.is_empty() {
            moved.push(format!("step {second} changed {}", spoken(&changes)));
        }
    }
    Judgment::read(
        if moved.is_empty() {
            Verdict::Held
        } else {
            Verdict::Violated(moved.join("; "))
        },
        &["C01-01"],
    )
}

/// L2. The machine after an undo is the machine before the apply the
/// undo reversed.
fn restored(steps: &[Step], elsewhere: &[usize], marks: &[Mark]) -> Judgment {
    let pairs = pairs(steps, elsewhere, applied, undone);
    if pairs.is_empty() {
        return Judgment::absent("no undo follows an apply in the steps".to_string());
    }
    let mut left = Vec::new();
    for (apply, undo) in pairs {
        let (Some(before), Some(after)) = (marks.get(apply - 1), marks.get(undo)) else {
            continue;
        };
        let changes = carve::across_an_undo(snapshot::diff(before, after));
        if !changes.is_empty() {
            left.push(format!(
                "the undo at step {undo} left {} of the apply at step {apply}",
                spoken(&changes)
            ));
        }
    }
    Judgment::read(
        if left.is_empty() {
            Verdict::Held
        } else {
            Verdict::Violated(left.join("; "))
        },
        &["C09-03"],
    )
}

/// The paths niwa's own installation owns. Uninstall takes these and
/// the binary; everything else in the home is the machine's.
///
/// The watcher is named by its plist and not by the directory holding
/// it: `~/Library/LaunchAgents` is where every agent on a Mac lives,
/// and one a scenario put there is a survivor like any other file in
/// the home (C13-02). The name is the one `src/watch.rs` writes.
const INSTALLED: [&str; 2] = [
    "~/.local/share/niwa",
    "~/Library/LaunchAgents/rs.niwa.watcher.plist",
];

/// Where the binary stands on a drill machine.
const BINARY: &str = "[bin]/niwa";

/// The config repo's script, which is the person's and not niwa's.
const CONFIG: &str = "~/.config/niwa/init.luau";

/// Is this path that one, or something inside it? A bare prefix would
/// read `~/.local/share/niwa-extra` as niwa's own directory.
fn under(path: &str, root: &str) -> bool {
    path == root
        || path
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// L6. Uninstall took niwa off the machine, kept what the rows say it
/// keeps, and left everything the scenario put there.
fn uninstalled(steps: &[Step], elsewhere: &[usize], marks: &[Mark]) -> Judgment {
    let Some(step) = steps
        .iter()
        .enumerate()
        .position(|(at, step)| !elsewhere.contains(&(at + 1)) && removed(step))
    else {
        return Judgment::absent("no uninstall stands in the steps".to_string());
    };
    let (Some(first), Some(before), Some(after)) =
        (marks.first(), marks.get(step), marks.get(step + 1))
    else {
        return Judgment::absent("the uninstall left no mark".to_string());
    };
    let mut broke = Vec::new();
    for gone in std::iter::once(BINARY).chain(INSTALLED) {
        if after.keys().any(|path| under(path, gone)) {
            broke.push(format!("{gone} is still there"));
        }
    }
    // The journal and its archives are the one thing uninstall keeps
    // without being asked, and `--purge` is the asking.
    let held = after.keys().any(|path| under(path, "~/.local/state/niwa"));
    match (purged(steps, step), held) {
        (true, true) => broke.push("--purge left the journal behind".to_string()),
        (false, false) => broke.push("the journal went with it".to_string()),
        _ => {}
    }
    // A config the machine came with is in neither diff below, so it
    // is named here. One the scenario wrote is a path it added, and
    // the pass over those holds it to surviving like any other.
    if first.contains_key(CONFIG) && !after.contains_key(CONFIG) {
        broke.push("the config repo went with it".to_string());
    }
    // C13-02 from the other side: what the scenario put on the
    // machine is not niwa's to take.
    for change in carve::kept(snapshot::diff(first, before)) {
        let snapshot::Change::Added(path) = &change else {
            continue;
        };
        if path.starts_with("~/")
            && !INSTALLED.iter().any(|held| under(path, held))
            && !after.contains_key(path)
        {
            broke.push(format!("{path} went with it"));
        }
    }
    Judgment::read(
        if broke.is_empty() {
            Verdict::Held
        } else {
            Verdict::Violated(broke.join("; "))
        },
        &["C11-04", "C13-02"],
    )
}

/// L3. Every file and link the plan speaks about is on the machine if
/// the plan says it is there, and is not if the plan says it would
/// make it. Those two kinds are the ones whose actual state is a path
/// this mark holds; a package's presence is its own tool's ledger,
/// and the contracts own that.
///
/// `unchecked` is no claim: the plan says outright it did not look.
///
/// A file niwa cannot read reads as a create (`src/plan.rs` answers
/// Create on any read error), and a create the mark calls present
/// would read here as a disagreement. No machine judged here holds
/// one: a path this runner cannot read fails the mark itself, which
/// is a red gate before any law runs.
fn reading(plan: &Injected, last: &Mark) -> Judgment {
    let Some(document) = document(&plan.text) else {
        // A config that will not load says nothing about whether the
        // three states agree, and it is the config's own report.
        return if plan.code == 1 {
            Judgment::absent("the injected plan could not read the config".to_string())
        } else {
            Judgment::read(
                Verdict::Violated(format!(
                    "the injected plan exited {} and printed no document",
                    plan.code
                )),
                &["C03-04"],
            )
        };
    };
    let mut disagreed = Vec::new();
    for item in document["items"].as_array().into_iter().flatten() {
        let (Some(identity), Some(action)) = (item["identity"].as_str(), item["action"].as_str())
        else {
            continue;
        };
        let Some(path) = ["file:", "link:"]
            .iter()
            .find_map(|kind| identity.strip_prefix(kind))
            .filter(|path| path.starts_with("~/"))
        else {
            continue;
        };
        let there = last.contains_key(path);
        match action {
            "in-sync" | "change" if !there => {
                disagreed.push(format!(
                    "the plan calls {path} {action}, and it is not there"
                ));
            }
            "create" if there => {
                disagreed.push(format!("the plan would create {path}, and it is there"));
            }
            _ => {}
        }
    }
    Judgment::read(
        if disagreed.is_empty() {
            Verdict::Held
        } else {
            Verdict::Violated(disagreed.join(", "))
        },
        &["C03-04"],
    )
}

/// L4. The injected plan laid no effect (C07-01), and every plan the
/// scenario ran told the apply that followed it what kind of run to
/// expect (C07-05).
///
/// The pending direction is read only where the plan promised a file
/// or a link it would create. A plan pends on rendered content
/// whenever the acknowledged spec drifted, even where the render
/// makes the bytes already on disk (`src/plan.rs`), and an apply that
/// writes those same bytes moves no mark. A create is the one pending
/// item whose absence afterwards a mark can see.
fn prediction(
    steps: &[Step],
    elsewhere: &[usize],
    marks: &[Mark],
    screens: &[Option<String>],
    last: &Mark,
    plan: Option<&Injected>,
) -> Judgment {
    let mut broke = Vec::new();
    if let Some(plan) = plan {
        let suppressed = carve::kept(snapshot::diff(last, &plan.after));
        if !suppressed.is_empty() {
            broke.push(format!("the injected plan changed {}", spoken(&suppressed)));
        }
    }
    let mut paired = false;
    for (first, second) in pairs(steps, elsewhere, planned, applied) {
        // Exit 2 is work pending and exit 0 is a machine already in
        // sync. A plan that failed predicted nothing.
        let Some(pending) = exit_of(steps, first).and_then(|exit| match exit {
            0 => Some(false),
            2 => Some(true),
            _ => None,
        }) else {
            continue;
        };
        let Some(changes) = between(marks, second) else {
            continue;
        };
        paired = true;
        let promised = screens
            .get(first - 1)
            .and_then(Option::as_ref)
            .is_some_and(|screen| promises_a_path(screen));
        if pending && changes.is_empty() && promised {
            broke.push(format!(
                "the plan at step {first} found work pending, and the apply at step {second} changed nothing"
            ));
        } else if !pending && !changes.is_empty() {
            broke.push(format!(
                "the plan at step {first} found nothing pending, and the apply at step {second} changed {}",
                spoken(&changes)
            ));
        }
    }
    // Both halves are read apart, and a law nothing was read for is
    // not a law that held.
    let rows: &'static [&'static str] = match (plan.is_some(), paired) {
        (true, true) => &["C07-01", "C07-05"],
        (true, false) => &["C07-01"],
        (false, true) => &["C07-05"],
        (false, false) => {
            return Judgment::absent(
                "no plan was injected, and no plan stands before an apply in the steps".to_string(),
            );
        }
    };
    Judgment::read(
        if broke.is_empty() {
            Verdict::Held
        } else {
            Verdict::Violated(broke.join("; "))
        },
        rows,
    )
}

/// Did this plan's screen promise a file or a link it would create?
///
/// Those are the creates a mark can see; a package's arrival is its
/// own tool's ledger. `plan --json` prints the items, and the human
/// screen prints one `+ ~/path` line for each.
fn promises_a_path(screen: &str) -> bool {
    if let Some(document) = document(screen) {
        return document["items"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|item| {
                item["action"].as_str() == Some("create")
                    && item["identity"].as_str().is_some_and(|identity| {
                        identity.starts_with("file:~/") || identity.starts_with("link:~/")
                    })
            });
    }
    screen
        .lines()
        .any(|line| line.trim_start().starts_with("+ ~/"))
}

/// What one step changed, outside the carve-outs. `marks[n]` is the
/// machine as step n left it, so step n's own diff runs from `n - 1`.
///
/// Every step this is asked about is an apply, so the stamp is carved
/// here too.
fn between(marks: &[Mark], step: usize) -> Option<Vec<snapshot::Change>> {
    let before = marks.get(step - 1)?;
    let after = marks.get(step)?;
    Some(carve::across_an_apply(snapshot::diff(before, after)))
}

/// An apply the laws can measure: the whole config, and it finished.
///
/// `--interactive` and `--only` apply part of the config on purpose,
/// so what they leave undone is a decision and not a disagreement.
/// An apply the scenario expected to fail applied whatever it reached
/// before it stopped. An apply the scenario killed is the same case
/// with no exit code to say so: it applied what it reached, and the
/// run after it has work left to do.
fn applied(step: &Step) -> bool {
    let Step::Run { command, options } = step else {
        return false;
    };
    command.get(1).is_some_and(|verb| verb == "apply")
        && options.exit == 0
        && options.kill.is_none()
        && !command
            .iter()
            .any(|word| word == "--interactive" || word == "--only")
}

/// The second apply of a pair L1 can read: one that was not told to
/// overwrite. `IDEMPOTENT` carries the reason. L2 still reads a
/// forced apply, because what undo reverses is whatever the apply
/// did.
fn unforced(step: &Step) -> bool {
    applied(step)
        && !matches!(step, Step::Run { command, .. }
            if command.iter().any(|word| word == "--force"))
}

fn planned(step: &Step) -> bool {
    matches!(step, Step::Run { command, .. } if command.get(1).is_some_and(|verb| verb == "plan"))
}

/// An undo that finished. One that did not reversed part of an apply,
/// and part of an apply is not what the row is about.
fn undone(step: &Step) -> bool {
    matches!(step, Step::Run { command, options }
        if command.get(1).is_some_and(|verb| verb == "undo") && options.exit == 0)
}

fn removed(step: &Step) -> bool {
    matches!(step, Step::Run { command, .. }
        if command.get(1).is_some_and(|verb| verb == "uninstall"))
}

/// Did the uninstall at this step ask for the journal too?
fn purged(steps: &[Step], step: usize) -> bool {
    matches!(steps.get(step), Some(Step::Run { command, .. })
        if command.iter().any(|word| word == "--purge"))
}

/// A step that leaves the machine as it found it, so two verbs it
/// stands between are still adjacent. Everything else parts them: a
/// config rewrites what is declared, and any other verb may move the
/// machine.
fn inert(step: &Step) -> bool {
    if let Step::Run { command, .. } = step {
        return matches!(command.get(1).map(String::as_str), Some("plan" | "check"));
    }
    // A config or a fixture rewrites what is declared, an `sh` step
    // exists to move the machine, and an install step lays a binary
    // and wires a profile, so two verbs any of them stands between
    // are two verbs with a change in between. Every other kind only
    // asks.
    step.asks()
}

/// Every pair of steps of these two shapes standing adjacent, as step
/// numbers a report and a mark both count from one. A step elsewhere is
/// neither half of a pair, and parts none.
fn pairs(
    steps: &[Step],
    elsewhere: &[usize],
    first: fn(&Step) -> bool,
    second: fn(&Step) -> bool,
) -> Vec<(usize, usize)> {
    let here = |at: usize| !elsewhere.contains(&(at + 1));
    let mut found = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        if !here(index) || !first(step) {
            continue;
        }
        let Some(next) = steps
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(at, held)| here(*at) && !inert(held))
        else {
            continue;
        };
        if second(next.1) {
            found.push((index + 1, next.0 + 1));
        }
    }
    found
}

/// What the scenario said a run step exits with, which is what it did
/// exit with: a step that exited otherwise never reached the laws.
fn exit_of(steps: &[Step], step: usize) -> Option<i32> {
    let Step::Run { options, .. } = steps.get(step - 1)? else {
        return None;
    };
    Some(options.exit)
}

/// L5. The doctor the pass injects finds a healthy machine, and
/// finding it changes nothing.
fn health(plan: &Injected, doctor: &Injected) -> Judgment {
    let rows: &'static [&'static str] = &["C09-19"];
    if doctor.code != 0 {
        let failed: Vec<&str> = doctor
            .text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('✗'))
            .collect();
        return Judgment::read(
            Verdict::Violated(format!(
                "niwa doctor exited {} · {}",
                doctor.code,
                failed.join(" · ")
            )),
            rows,
        );
    }
    let moved = carve::kept(snapshot::diff(&plan.after, &doctor.after));
    Judgment::read(
        if moved.is_empty() {
            Verdict::Held
        } else {
            Verdict::Violated(format!("niwa doctor changed {}", spoken(&moved)))
        },
        rows,
    )
}

/// The one JSON document `plan --json` prints. It is one line, and
/// the terminal the pass injects through carries nothing else that
/// starts with a brace.
fn document(text: &str) -> Option<serde_json::Value> {
    text.lines()
        .find(|line| line.starts_with('{'))
        .and_then(|line| serde_json::from_str(line).ok())
}

/// What a law names on the one line a report gives it. The whole
/// picture is in the diff the machine keeps.
fn spoken(changes: &[snapshot::Change]) -> String {
    changes
        .iter()
        .map(snapshot::Change::spoken)
        .collect::<Vec<String>>()
        .join(", ")
}

/// One verb the law pass runs, on the machine as it stands.
fn inject(machine: &Machine, argv: &[&str]) -> Result<Injected, Trouble> {
    let mut command = machine.command();
    command.args(argv);
    let transcript = spawn::converse(command, &[], machine.deadlines().injected)?;
    let after = machine.mark().map_err(|happened| {
        Trouble::plain(
            happened,
            "the machine can be read after every injected verb".to_string(),
        )
    })?;
    Ok(Injected {
        code: transcript.code,
        text: transcript.text,
        after: after.held,
    })
}

/// One line per law, left on the machine a failure keeps. Each line
/// names the rows the law is bound to, so a law that looks wrong is
/// read against the words it comes from. What one run read of them is
/// the citation block's business, not this file's.
pub fn verdicts(judged: &[(&'static Law, Judgment)]) -> String {
    use std::fmt::Write as _;
    let mut rendered = String::new();
    for (law, judgment) in judged {
        let rows = law.rows.join(", ");
        let _ = match &judgment.verdict {
            Verdict::Held => writeln!(rendered, "{} · judged · {rows} · {}", law.id, law.title),
            Verdict::NotApplicable(why) => {
                writeln!(rendered, "{} · not applicable · {rows} · {why}", law.id)
            }
            Verdict::Violated(what) => {
                writeln!(rendered, "{} · violated · {rows} · {what}", law.id)
            }
        };
    }
    rendered
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use std::path::Path;

    use super::*;
    use snapshot::take;

    /// A machine holding the named paths under its home, and the mark
    /// of it.
    fn machine(paths: &[&str]) -> (tempfile::TempDir, Mark) {
        let root = tempfile::tempdir().unwrap();
        for path in paths {
            lay(root.path(), path);
        }
        let mark = take(root.path());
        (root, mark)
    }

    fn lay(root: &Path, path: &str) {
        let target = root.join("home").join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(target, "held").unwrap();
    }

    /// One injected verb's outcome, with the machine it left.
    fn injected(code: i32, text: &str, after: Mark) -> Injected {
        Injected {
            code,
            text: text.to_string(),
            after,
        }
    }

    fn document(items: &str) -> String {
        format!("{{\"version\":1,\"items\":[{items}]}}")
    }

    fn item(identity: &str, action: &str) -> String {
        format!("{{\"identity\":\"{identity}\",\"action\":\"{action}\"}}")
    }

    fn options(exit: i32) -> crate::scenario::RunOptions {
        crate::scenario::RunOptions {
            exit,
            deadline: Some(std::time::Duration::from_secs(1)),
            snapshot: None,
            kill: None,
            screen: crate::scenario::Screen::Terminal(Vec::new()),
            stdin: None,
            contains: Vec::new(),
            lacks: Vec::new(),
        }
    }

    fn run(command: &[&str], exit: i32) -> Step {
        Step::Run {
            command: command.iter().map(ToString::to_string).collect(),
            options: options(exit),
        }
    }

    fn apply(exit: i32) -> Step {
        run(&["niwa", "apply", "--yes"], exit)
    }

    fn planning(exit: i32) -> Step {
        run(&["niwa", "plan"], exit)
    }

    /// A machine with niwa on its PATH and the paths under its home.
    fn installed(paths: &[&str]) -> (tempfile::TempDir, Mark) {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("bin")).unwrap();
        std::fs::write(root.path().join("bin/niwa"), "the binary").unwrap();
        for path in paths {
            lay(root.path(), path);
        }
        let mark = take(root.path());
        (root, mark)
    }

    /// The machine as a scenario's config left it, with niwa on it.
    fn lived_in() -> (tempfile::TempDir, Mark) {
        installed(&[
            ".config/niwa/init.luau",
            ".local/state/niwa/journal.json",
            ".kept-by-the-case",
        ])
    }

    fn undo() -> Step {
        run(&["niwa", "undo", "--yes"], 0)
    }

    fn uninstall() -> Step {
        run(&["niwa", "uninstall"], 0)
    }

    fn assertion() -> Step {
        Step::File {
            path: "~/.zshrc".to_string(),
            present: true,
        }
    }

    fn violation(judgment: &Judgment) -> String {
        match &judgment.verdict {
            Verdict::Violated(what) => what.clone(),
            Verdict::Held => panic!("the law judged the machine lawful"),
            Verdict::NotApplicable(why) => panic!("the law did not apply: {why}"),
        }
    }

    /// Did the law hold, and on the rows it says it read? Every
    /// judgment pins both: a citation is only as true as the row it
    /// names.
    fn judged(judgment: &Judgment, rows: &[&str]) -> bool {
        matches!(judgment.verdict, Verdict::Held) && judgment.rows == rows
    }

    fn absent(judgment: &Judgment) -> bool {
        matches!(judgment.verdict, Verdict::NotApplicable(_)) && judgment.rows.is_empty()
    }

    /// The negative control: the second apply of a pair moved the
    /// machine, which is the one thing L1 is here to catch.
    #[test]
    fn a_second_apply_that_moved_the_machine_violates_l1() {
        let (root, first) = machine(&[".zshrc"]);
        let second = take(root.path());
        lay(root.path(), ".hushlogin");
        let third = take(root.path());
        assert_eq!(
            violation(&idempotent(
                &[apply(0), apply(0)],
                &[],
                &[first, second, third]
            )),
            "step 2 changed + ~/.hushlogin"
        );
    }

    /// "Almost nothing" is the journal and the archives beside it.
    #[test]
    fn a_second_apply_that_only_archived_is_judged() {
        let (root, first) = machine(&[".zshrc", ".local/state/niwa/journal.json"]);
        let second = take(root.path());
        lay(root.path(), ".local/state/niwa/archive/1/zshrc");
        let third = take(root.path());
        assert!(judged(
            &idempotent(&[apply(0), apply(0)], &[], &[first, second, third]),
            &["C01-01"]
        ));
    }

    /// A file assertion and a plan leave the machine as they found
    /// it, so the applies on either side are still adjacent.
    #[test]
    fn a_plan_between_two_applies_leaves_them_adjacent() {
        let (root, first) = machine(&[".zshrc"]);
        let second = take(root.path());
        let third = take(root.path());
        let fourth = take(root.path());
        lay(root.path(), ".hushlogin");
        let fifth = take(root.path());
        let steps = [apply(0), assertion(), planning(0), apply(0)];
        let marks = [first, second, third, fourth, fifth];
        assert!(
            violation(&idempotent(&steps, &[], &marks)).contains("step 4 changed"),
            "the pair was not found"
        );
    }

    /// Another machine's steps leave this one as they found it, even a
    /// config and an apply, so this machine's applies on either side
    /// are still adjacent. The step numbers are the scenario's own.
    /// An uninstall on another machine is no uninstall here.
    #[test]
    fn steps_on_another_machine_part_nothing_here() {
        let (root, first) = machine(&[".zshrc"]);
        let second = take(root.path());
        let third = take(root.path());
        let fourth = take(root.path());
        lay(root.path(), ".hushlogin");
        let fifth = take(root.path());
        let steps = [apply(0), Step::Config(String::new()), apply(0), apply(0)];
        let marks = [first, second, third, fourth, fifth];
        assert_eq!(
            violation(&idempotent(&steps, &[2, 3], &marks)),
            "step 4 changed + ~/.hushlogin"
        );
        assert!(absent(&idempotent(&steps, &[1, 2, 3], &marks)));
        assert!(absent(&uninstalled(
            &[apply(0), uninstall()],
            &[2],
            &marks[..3]
        )));
    }

    /// A config between two applies is a different config, and the
    /// row is about applying the same one twice. A fixture lays a whole
    /// config, so it parts them the same way.
    #[test]
    fn a_config_between_two_applies_parts_them() {
        let (_root, mark) = machine(&[]);
        for between in [
            Step::Config(String::new()),
            Step::Fixture("example".to_string()),
        ] {
            let steps = [apply(0), between, apply(0)];
            assert!(absent(&idempotent(
                &steps,
                &[],
                std::slice::from_ref(&mark)
            )));
        }
    }

    /// `--force` overwrites what the apply before it protected, so the
    /// machine did not already match the config and the row is about
    /// one that did.
    #[test]
    fn an_apply_told_to_overwrite_is_no_second_apply() {
        let (_root, mark) = machine(&[]);
        let steps = [apply(0), run(&["niwa", "apply", "--yes", "--force"], 0)];
        assert!(absent(&idempotent(
            &steps,
            &[],
            std::slice::from_ref(&mark)
        )));
    }

    /// L2 still reads it: what undo reverses is whatever the apply
    /// before it did, forced or not.
    #[test]
    fn an_undo_after_a_forced_apply_is_still_a_pair() {
        let (root, first) = machine(&[]);
        lay(root.path(), ".written-by-the-apply");
        let second = take(root.path());
        std::fs::remove_file(root.path().join("home/.written-by-the-apply")).unwrap();
        let third = take(root.path());
        let forced = run(&["niwa", "apply", "--yes", "--force"], 0);
        assert!(judged(
            &restored(&[forced, undo()], &[], &[first, second, third]),
            &["C09-03"]
        ));
    }

    /// An interactive apply does part of the config by decision, so
    /// the run after it is not a second apply of the same work.
    #[test]
    fn two_interactive_applies_are_no_pair() {
        let (_root, mark) = machine(&[]);
        let steps = [
            run(&["niwa", "apply", "--interactive"], 0),
            run(&["niwa", "apply", "--interactive"], 0),
        ];
        assert!(absent(&idempotent(
            &steps,
            &[],
            std::slice::from_ref(&mark)
        )));
    }

    /// A killed apply applied only what it reached, and it carries no
    /// exit code to say so. Reading it as a converged machine would
    /// hold the apply after it to changing nothing, which is the
    /// opposite of what a re-run after an interruption does.
    #[test]
    fn a_killed_apply_is_no_second_apply() {
        let (_root, mark) = machine(&[]);
        let killed = Step::Run {
            command: ["niwa", "apply", "--yes"]
                .iter()
                .map(ToString::to_string)
                .collect(),
            options: crate::scenario::RunOptions {
                kill: Some(8),
                ..options(0)
            },
        };
        assert!(absent(&idempotent(
            &[killed, apply(0)],
            &[],
            std::slice::from_ref(&mark)
        )));
    }

    /// An apply the scenario expected to fail applied only what it
    /// reached, so the apply after it has work left to do.
    #[test]
    fn an_apply_that_failed_is_no_pair() {
        let (_root, mark) = machine(&[]);
        assert!(absent(&idempotent(
            &[apply(1), apply(0)],
            &[],
            std::slice::from_ref(&mark)
        )));
    }

    /// The negative control: the undo gave back one of the two files
    /// the apply wrote and kept the other.
    #[test]
    fn an_undo_that_left_the_applys_file_violates_l2() {
        let (root, first) = machine(&[]);
        lay(root.path(), ".written-by-the-apply");
        let second = take(root.path());
        let third = take(root.path());
        assert_eq!(
            violation(&restored(&[apply(0), undo()], &[], &[first, second, third])),
            "the undo at step 2 left + ~/.written-by-the-apply of the apply at step 1"
        );
    }

    #[test]
    fn an_undo_that_put_the_machine_back_is_judged() {
        let (root, first) = machine(&[]);
        lay(root.path(), ".written-by-the-apply");
        let second = take(root.path());
        std::fs::remove_file(root.path().join("home/.written-by-the-apply")).unwrap();
        let third = take(root.path());
        assert!(judged(
            &restored(&[apply(0), undo()], &[], &[first, second, third]),
            &["C09-03"]
        ));
    }

    #[test]
    fn an_undo_with_no_apply_before_it_does_not_apply() {
        let (_root, mark) = machine(&[]);
        assert!(absent(&restored(
            &[undo()],
            &[],
            std::slice::from_ref(&mark)
        )));
    }

    /// The negative control: uninstall is the one verb that takes the
    /// binary, and a binary still standing is the law's whole point.
    #[test]
    fn an_uninstall_that_left_the_binary_violates_l6() {
        let (root, first) = lived_in();
        let before = take(root.path());
        let after = take(root.path());
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), uninstall()],
                &[],
                &[first, before, after]
            )),
            "[bin]/niwa is still there"
        );
    }

    #[test]
    fn an_uninstall_that_took_the_journal_violates_l6() {
        let (root, first) = lived_in();
        let before = take(root.path());
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        std::fs::remove_dir_all(root.path().join("home/.local/state/niwa")).unwrap();
        let after = take(root.path());
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), uninstall()],
                &[],
                &[first, before, after]
            )),
            "the journal went with it"
        );
    }

    /// C13-02 from the other side: a file the config laid down is the
    /// machine's, and uninstall never installed it.
    #[test]
    fn an_uninstall_that_took_a_file_the_case_made_violates_l6() {
        let (root, first) = lived_in();
        lay(root.path(), ".made-by-the-apply");
        let before = take(root.path());
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        std::fs::remove_file(root.path().join("home/.made-by-the-apply")).unwrap();
        let after = take(root.path());
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), uninstall()],
                &[],
                &[first, before, after]
            )),
            "~/.made-by-the-apply went with it"
        );
    }

    #[test]
    fn an_uninstall_that_took_only_niwa_is_judged() {
        let (root, first) = lived_in();
        lay(root.path(), ".local/share/niwa/types.luau");
        let before = take(root.path());
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        std::fs::remove_dir_all(root.path().join("home/.local/share/niwa")).unwrap();
        let after = take(root.path());
        assert!(judged(
            &uninstalled(&[apply(0), uninstall()], &[], &[first, before, after]),
            &["C11-04", "C13-02"]
        ));
    }

    /// A directory whose name only begins with niwa's is another
    /// tool's, and uninstall taking it would be a violation.
    #[test]
    fn a_name_that_only_begins_with_niwas_is_not_niwas() {
        assert!(under("~/.local/share/niwa", "~/.local/share/niwa"));
        assert!(under(
            "~/.local/share/niwa/types.luau",
            "~/.local/share/niwa"
        ));
        assert!(!under("~/.local/share/niwa-extra", "~/.local/share/niwa"));
    }

    /// The watcher's plist is niwa's; the directory holding it is
    /// where every agent on a Mac lives.
    #[test]
    fn an_uninstall_that_left_the_watcher_violates_l6() {
        let (root, first) = lived_in();
        lay(root.path(), "Library/LaunchAgents/rs.niwa.watcher.plist");
        let before = take(root.path());
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        let after = take(root.path());
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), uninstall()],
                &[],
                &[first, before, after]
            )),
            "~/Library/LaunchAgents/rs.niwa.watcher.plist is still there"
        );
    }

    /// C13-02 again: an agent the scenario declared is the machine's,
    /// and it stands in the directory niwa's own watcher stands in.
    #[test]
    fn an_uninstall_that_took_another_agent_violates_l6() {
        let (root, first) = lived_in();
        lay(root.path(), "Library/LaunchAgents/com.example.backup.plist");
        let before = take(root.path());
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        std::fs::remove_file(
            root.path()
                .join("home/Library/LaunchAgents/com.example.backup.plist"),
        )
        .unwrap();
        let after = take(root.path());
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), uninstall()],
                &[],
                &[first, before, after]
            )),
            "~/Library/LaunchAgents/com.example.backup.plist went with it"
        );
    }

    /// `--purge` is the one way to ask for the journal too, and a
    /// purge that kept it did not do what it was asked.
    #[test]
    fn a_purge_that_kept_the_journal_violates_l6() {
        let (root, first) = lived_in();
        let before = take(root.path());
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        let after = take(root.path());
        let purge = run(&["niwa", "uninstall", "--purge"], 0);
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), purge],
                &[],
                &[first, before, after]
            )),
            "--purge left the journal behind"
        );
    }

    #[test]
    fn a_scenario_with_no_uninstall_does_not_apply() {
        let (_root, mark) = machine(&[]);
        assert!(absent(&uninstalled(
            &[apply(0)],
            &[],
            std::slice::from_ref(&mark)
        )));
    }

    /// What a plan step printed, for a pair the law reads. The screen
    /// belongs to step one, and the apply at step two prints its own.
    fn screens(plan: &str) -> [Option<String>; 2] {
        [Some(plan.to_string()), None]
    }

    /// The negative control: the plan said it would create a file,
    /// and the apply after it laid nothing down.
    #[test]
    fn a_pending_plan_whose_apply_changed_nothing_violates_l4() {
        let (root, first) = machine(&[".zshrc"]);
        let second = take(root.path());
        let third = take(root.path());
        let last = take(root.path());
        let plan = injected(2, "", take(root.path()));
        assert_eq!(
            violation(&prediction(
                &[planning(2), apply(0)],
                &[],
                &[first, second, third],
                &screens("+ ~/.hushlogin\n~ 1 checked · 1 would change\n"),
                &last,
                Some(&plan)
            )),
            "the plan at step 1 found work pending, and the apply at step 2 changed nothing"
        );
    }

    /// A rendered file pends whenever the acknowledged spec drifted,
    /// and the apply that rewrites the bytes already on disk moves no
    /// mark. Only a create the apply never laid is a broken
    /// prediction.
    #[test]
    fn a_pending_plan_promising_no_path_is_judged_when_nothing_moved() {
        let (root, first) = machine(&[".netrc"]);
        let second = take(root.path());
        let third = take(root.path());
        let last = take(root.path());
        let plan = injected(2, "", take(root.path()));
        assert!(judged(
            &prediction(
                &[planning(2), apply(0)],
                &[],
                &[first, second, third],
                &screens("~ ~/.netrc · rendered content\n~ 1 checked · 1 would change\n"),
                &last,
                Some(&plan)
            ),
            &["C07-01", "C07-05"]
        ));
    }

    #[test]
    fn an_in_sync_plan_whose_apply_moved_the_machine_violates_l4() {
        let (root, first) = machine(&[".zshrc"]);
        let second = take(root.path());
        lay(root.path(), ".hushlogin");
        let third = take(root.path());
        let last = take(root.path());
        let plan = injected(0, "", take(root.path()));
        assert_eq!(
            violation(&prediction(
                &[planning(0), apply(0)],
                &[],
                &[first, second, third],
                &screens("✓ 1 resource · nothing to do\n"),
                &last,
                Some(&plan)
            )),
            "the plan at step 1 found nothing pending, and the apply at step 2 changed + ~/.hushlogin"
        );
    }

    #[test]
    fn a_pending_plan_whose_apply_moved_the_machine_is_judged() {
        let (root, first) = machine(&[".zshrc"]);
        let second = take(root.path());
        lay(root.path(), ".hushlogin");
        let third = take(root.path());
        let last = take(root.path());
        let plan = injected(2, "", take(root.path()));
        assert!(judged(
            &prediction(
                &[planning(2), apply(0)],
                &[],
                &[first, second, third],
                &screens("+ ~/.hushlogin\n~ 1 checked · 1 would change\n"),
                &last,
                Some(&plan)
            ),
            &["C07-01", "C07-05"]
        ));
    }

    /// A `--json` plan prints the items instead of the screen, and a
    /// create of a file reads the same from either.
    #[test]
    fn a_json_plans_create_is_a_promise_too() {
        assert!(promises_a_path(&document(&item("file:~/.zshrc", "create"))));
        assert!(promises_a_path(&document(&item("link:~/.vimrc", "create"))));
        assert!(!promises_a_path(&document(&item(
            "brew.formula:hello",
            "create"
        ))));
        assert!(!promises_a_path(&document(&item(
            "file:~/.zshrc",
            "change"
        ))));
    }

    #[test]
    fn a_plan_that_agrees_with_the_machine_is_judged() {
        let (_root, mark) = machine(&[".zshrc"]);
        let text = document(&format!(
            "{},{}",
            item("file:~/.zshrc", "in-sync"),
            item("file:~/.hushlogin", "create")
        ));
        let plan = injected(2, &text, Mark::new());
        assert!(judged(&reading(&plan, &mark), &["C03-04"]));
    }

    /// The negative control: a plan calling a file in sync when the
    /// file is not on the machine is exactly what L3 exists to catch.
    #[test]
    fn a_file_the_plan_calls_in_sync_and_is_not_there_violates_l3() {
        let (_root, mark) = machine(&[]);
        let plan = injected(0, &document(&item("file:~/.zshrc", "in-sync")), Mark::new());
        assert_eq!(
            violation(&reading(&plan, &mark)),
            "the plan calls ~/.zshrc in-sync, and it is not there"
        );
    }

    #[test]
    fn a_file_the_plan_would_create_and_is_there_violates_l3() {
        let (_root, mark) = machine(&[".zshrc"]);
        let plan = injected(2, &document(&item("file:~/.zshrc", "create")), Mark::new());
        assert_eq!(
            violation(&reading(&plan, &mark)),
            "the plan would create ~/.zshrc, and it is there"
        );
    }

    /// A package's presence is its own tool's ledger, and `unchecked`
    /// says outright that nothing was read.
    #[test]
    fn other_kinds_and_unchecked_items_are_no_claim() {
        let (_root, mark) = machine(&[]);
        let text = document(&format!(
            "{},{}",
            item("brew.formula:jq", "in-sync"),
            item("file:~/.zshrc", "unchecked")
        ));
        let plan = injected(0, &text, Mark::new());
        assert!(judged(&reading(&plan, &mark), &["C03-04"]));
    }

    #[test]
    fn a_plan_that_printed_no_document_violates_l3() {
        let (_root, mark) = machine(&[]);
        let plan = injected(0, "✓ everything is in sync\n", Mark::new());
        assert_eq!(
            violation(&reading(&plan, &mark)),
            "the injected plan exited 0 and printed no document"
        );
    }

    /// A config that will not load says nothing about whether the
    /// three states agree.
    #[test]
    fn a_plan_that_could_not_read_the_config_does_not_apply() {
        let (_root, mark) = machine(&[]);
        let plan = injected(1, "✗ loading the config\n", Mark::new());
        assert!(absent(&reading(&plan, &mark)));
    }

    #[test]
    fn a_plan_that_laid_an_effect_violates_l4() {
        let (root, before) = machine(&[".zshrc"]);
        lay(root.path(), ".hushlogin");
        let plan = injected(2, "", take(root.path()));
        assert_eq!(
            violation(&prediction(&[], &[], &[], &[], &before, Some(&plan))),
            "the injected plan changed + ~/.hushlogin"
        );
    }

    /// niwa's own state directory is bookkeeping, and a law that read
    /// it as an effect would be stricter than C07-01.
    #[test]
    fn a_plan_that_only_moved_niwas_bookkeeping_is_judged() {
        let (root, before) = machine(&[".zshrc", ".local/state/niwa/journal.json"]);
        lay(root.path(), ".local/state/niwa/digest.json");
        let plan = injected(2, "", take(root.path()));
        assert!(judged(
            &prediction(&[], &[], &[], &[], &before, Some(&plan)),
            &["C07-01"]
        ));
    }

    #[test]
    fn a_doctor_that_found_trouble_violates_l5() {
        let (_root, mark) = machine(&[]);
        let plan = injected(0, "", mark);
        let doctor = injected(1, "✗ the journal: it does not read\n", Mark::new());
        assert_eq!(
            violation(&health(&plan, &doctor)),
            "niwa doctor exited 1 · ✗ the journal: it does not read"
        );
    }

    #[test]
    fn a_doctor_that_changed_the_machine_violates_l5() {
        let (root, after_plan) = machine(&[".zshrc"]);
        lay(root.path(), ".hushlogin");
        let plan = injected(0, "", after_plan);
        let doctor = injected(0, "", take(root.path()));
        assert_eq!(
            violation(&health(&plan, &doctor)),
            "niwa doctor changed + ~/.hushlogin"
        );
    }

    #[test]
    fn a_verdict_line_names_the_rows_the_law_comes_from() {
        let rendered = verdicts(&[(
            &READING,
            Judgment::read(Verdict::Violated("nothing agrees".to_string()), &["C03-04"]),
        )]);
        assert_eq!(rendered, "L3 · violated · C03-04 · nothing agrees\n");
    }

    /// The six laws, and the ten rows the spec binds them to. A law
    /// that gained or lost a row changed what the drills claim, and
    /// that is a change made here on purpose or not at all.
    #[test]
    fn the_laws_are_the_six_and_their_rows_the_ten() {
        assert_eq!(ALL.map(|law| law.id), ["L1", "L2", "L3", "L4", "L5", "L6"]);
        let mut rows: Vec<&str> = ALL
            .iter()
            .flat_map(|law| law.rows.iter().copied())
            .collect();
        rows.sort_unstable();
        assert_eq!(
            rows,
            [
                "C01-01", "C03-04", "C05-30", "C07-01", "C07-05", "C09-03", "C09-05", "C09-19",
                "C11-04", "C13-02"
            ]
        );
    }

    /// A law with no row is a law with no boundary, and a row id that
    /// is not shaped like one resolves against nothing.
    #[test]
    fn every_law_names_rows_the_matrix_can_hold() {
        for law in ALL {
            assert!(!law.rows.is_empty(), "{} names no row", law.id);
            for row in law.rows {
                assert!(
                    crate::scenario::names_a_row(row),
                    "{} cites {row}, which is no claims matrix row",
                    law.id
                );
            }
        }
    }
}
