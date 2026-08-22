//! Reading the churn window: what one machine's operating system moves
//! while nothing of ours is running.
//!
//! `drills doctor --churn` boots a pinned image on a clone, or reads the
//! hosted runner it is already on, marks the machine, leaves it alone
//! for a quiet window with one login shell opened and closed, and marks
//! it again. What moved between the two marks is what the operating
//! system does on its own, and it is what `drills/churn/<state>.luau`
//! freezes. niwa never runs here: a path that moved moved because the
//! machine moved it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use crate::images::{FILE, Images};
use crate::report::refusal;
use crate::vm;

/// `drills doctor --churn`: read what one base state's image moves
/// while nothing else is running.
///
/// The list a law is held to is harvested rather than written down
/// from memory. The guest is booted, settled, marked, left alone for
/// five minutes with one login shell opened and closed, and marked
/// again. What moved between the two marks is what macOS does on its
/// own, and it is what `drills/churn/<state>.luau` freezes.
///
/// niwa is on the guest's disk and never runs. A path that moved here
/// moved because the operating system moved it.
///
/// What is already frozen is left out of the report: the first
/// harvest of an image reads everything, and every harvest after it
/// reads what the frozen list does not yet name. A harvest that finds
/// nothing is the list holding.
///
/// `unseeded` reads the window against no list at all, whatever is
/// frozen. It is how a list is read again from nothing rather than
/// only added to, which is what a list that has grown too wide needs:
/// a blanket entry hides every path under it, and a harvest seeded
/// with that entry would never name one of them again.
pub fn read(repo: &Path, state: &str, unseeded: bool, busy: bool) -> ExitCode {
    let outcome = if state == RUNNER {
        here(repo, unseeded, busy)
    } else {
        on_a_clone(repo, state, unseeded, busy)
    };
    match outcome {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!("{refusal}");
            ExitCode::FAILURE
        }
    }
}

/// How long the guest is left alone between the two marks.
///
/// It is five minutes because that is longer than any scenario in the
/// catalog, so a path that has not moved inside it will not move
/// inside one.
const WINDOW: Duration = Duration::from_mins(5);

/// The word that says the machine to harvest is the one this process
/// is on. Nothing is booted: a hosted runner is already the machine,
/// and what its image moves on its own can only be read there.
const RUNNER: &str = "runner";

fn on_a_clone(repo: &Path, state: &str, unseeded: bool, busy: bool) -> Result<String, String> {
    use std::fmt::Write as _;
    let unwindowed = |detail: &str| {
        refusal(
            "harvesting what the image moves on its own",
            detail,
            &format!("run {} doctor --churn <state> again", crate::report::DRILLS),
        )
    };
    let images = Images::load(repo).map_err(|refused| crate::doctor::unread(&refused))?;
    let image = images
        .state(state)
        .ok_or_else(|| unwindowed(&format!("{FILE} pins no base state called \"{state}\"")))?;
    let (niwa, contracts) = crate::equipment()?;
    let tier = crate::real::Run::open(
        &crate::real::Tier {
            world: crate::machine::World::Real,
            vms: 1,
            keep: false,
            // A harvest reads one pinned image on a guest of its own.
            runner: false,
            label: None,
            slot: 0,
        },
        &niwa,
        // Reading an image is not a run of its own; it leaves any
        // ledger a run left where it stands.
        false,
    )?;
    let pin = vm::drive::Pin {
        image: &image.name(),
        user: &image.user,
        password: &image.password,
    };
    let name = vm::drive::named(&format!("churn-{state}"), 0);
    let running = vm::drive::Running::boot(&pin, &name, tier.payload(), tier.keys())
        .map_err(|refused| unwindowed(refused.happened()))?;
    let host = running.host(&image.user);
    let churn = crate::machine::Churn {
        file: image.churn.clone(),
        paths: crate::churn::seed(repo, &images, image, unseeded)?,
    };
    let held = read_the_window(&contracts, &niwa, &running, &image.user, &host, churn, busy);
    running.taken(false);
    let moved = held?;
    let against = if unseeded {
        "no frozen list at all".to_string()
    } else {
        format!("{}/{}.luau", crate::churn::DIRECTORY, image.churn)
    };
    let mut report = told(state, &moved, &against, busy);
    let _ = writeln!(
        report,
        "freeze what is the operating system's in {}/{}.luau, each path with the mechanism that \
         moves it",
        crate::churn::DIRECTORY,
        image.churn
    );
    Ok(report)
}

/// What one harvest found, in the words of the window it read.
///
/// An idle window is the machine alone, so everything in it is the
/// operating system's. A busy window ran the catalog, so it also holds
/// what the cases themselves did. Every path a case was running for is
/// marked with that case, so the lines left unmarked are the ones the
/// machine moved with nothing of ours going: those are the candidates,
/// and a person is still the one who decides.
fn told(state: &str, moved: &[String], against: &str, busy: bool) -> String {
    use std::fmt::Write as _;
    let window = if busy {
        "while the catalog ran".to_string()
    } else {
        format!("in {} minutes with niwa absent", WINDOW.as_secs() / 60)
    };
    let mut report = format!(
        "{} path{} moved on {state} {window} that {against} does not already name\n",
        moved.len(),
        if moved.len() == 1 { "" } else { "s" },
    );
    for line in moved {
        let _ = writeln!(report, "  {line}");
    }
    if busy {
        let _ = writeln!(
            report,
            "a line naming a case moved while that case was running, so it is the case's work \
             until somebody shows otherwise; freeze the unmarked ones"
        );
    }
    report
}

/// Which case was running when a path moved, for the lines of a busy
/// window.
///
/// It is attribution by the clock and not by what a config declared:
/// what a case declares is Luau, and the machine cannot read it. A
/// path that moved inside one case's marks is that case's until
/// somebody shows the machine moves it anyway.
type Attributed = std::collections::BTreeMap<String, String>;

/// The window's changes, each one marked with the case that was
/// running when it moved.
fn spoken(moved: &[crate::laws::snapshot::Change], attributed: &Attributed) -> Vec<String> {
    moved
        .iter()
        .map(|change| {
            attributed.get(change.path()).map_or_else(
                || change.spoken(),
                |case| format!("{} · {case} was running", change.spoken()),
            )
        })
        .collect()
}

/// One login shell on this computer, opened and closed. It is what an
/// idle window is filled with, and it is the same thing the clone tier
/// asks its guest for over the connection.
fn shell() -> Result<(), String> {
    let mut command = std::process::Command::new("/bin/zsh");
    command.args(["-lc", "true"]);
    crate::spawn::piped(command, None, crate::spawn::ASKING)
        .map(|_| ())
        .map_err(|trouble| {
            refusal(
                "opening one login shell inside the window",
                &trouble.happened,
                "run zsh -lc true by hand and fix what it says",
            )
        })
}

/// Harvest the machine this process is on.
///
/// A hosted runner is not cloned and not booted: it is already the
/// machine, and the facts `hosted.rs` reads are what say it may be
/// treated as one. The marks are taken through a slot, so what is
/// read is exactly what a case's own laws read and nothing else.
fn here(repo: &Path, unseeded: bool, busy: bool) -> Result<String, String> {
    use std::fmt::Write as _;
    let marked = crate::hosted::marked(
        &crate::hosted::environment(),
        &|path| path.is_dir(),
        &crate::hosted::passwd,
    )?;
    let file = crate::churn::runner(&marked.image_os);
    let (niwa, contracts) = crate::equipment()?;
    let seeded = if unseeded || !crate::churn::frozen(repo, &file) {
        Vec::new()
    } else {
        crate::churn::hosted(repo, &marked)?
    };
    let slot = |case: &str| {
        crate::machine::Standing::Slot(crate::machine::Slot {
            case: case.to_string(),
            temp: marked.temp.clone(),
            under: marked.home.clone(),
            by: marked.by.clone(),
            churn: crate::machine::Churn {
                file: file.clone(),
                paths: seeded.clone(),
            },
            release: None,
        })
    };
    let machine = crate::machine::Machine::new(
        "churn",
        &contracts,
        Vec::new(),
        &niwa,
        &[],
        crate::machine::World::Real,
        slot("churn"),
    )?;
    let before = machine.mark()?;
    let attributed = window(
        &niwa,
        &contracts,
        busy,
        &|case| slot(case),
        &machine,
        &shell,
    )?;
    let after = machine.mark()?;
    let moved = spoken(
        &crate::laws::snapshot::diff(&before.held, &after.held),
        &attributed,
    );
    let against = if seeded.is_empty() {
        "no frozen list at all".to_string()
    } else {
        format!("{}/{file}.luau", crate::churn::DIRECTORY)
    };
    let mut report = told(&marked.image_os, &moved, &against, busy);
    let _ = writeln!(
        report,
        "freeze what is the operating system's in {}/{file}.luau, under harvested {{ image = \
         \"{}\", version = \"{}\" }}, each path with the mechanism that moves it",
        crate::churn::DIRECTORY,
        marked.image_os,
        marked.image_version
    );
    Ok(report)
}

/// What fills the window between the two marks, and which case was
/// running for each path that moved inside it.
///
/// An idle window is the machine left alone with one login shell
/// opened and closed, which is the smallest thing that stands for a
/// person using it, and nothing in it is attributable to anything.
/// A busy window is the real-world catalog run on that machine: what
/// an image moves while work is happening is not what it moves while
/// nothing is, and the machines this tier judges are always working.
/// The verdicts are thrown away, because a harvest is a load and never
/// a gate. The marks either side of each case are kept: they are what
/// tells the machine's own work from the catalog's.
fn window(
    niwa: &Path,
    contracts: &crate::contract::Contracts,
    busy: bool,
    standing: &dyn Fn(&str) -> crate::machine::Standing,
    marking: &crate::machine::Machine,
    idle: &dyn Fn() -> Result<(), String>,
) -> Result<Attributed, String> {
    let mut attributed = Attributed::new();
    if !busy {
        std::thread::sleep(WINDOW / 2);
        idle()?;
        std::thread::sleep(WINDOW / 2);
        return Ok(attributed);
    }
    for path in crate::discover(&Path::new(crate::REPO).join("drills/scenarios"), None)? {
        let scenario = crate::scenario::load(&path)?;
        if !scenario.worlds.holds(crate::machine::World::Real) {
            continue;
        }
        let standing = standing(&scenario.id);
        let before = marking.mark()?;
        let _ = crate::execute::scenario(
            &scenario,
            &path,
            niwa,
            contracts,
            crate::machine::World::Real,
            standing,
        );
        let after = marking.mark()?;
        for change in crate::laws::snapshot::diff(&before.held, &after.held) {
            // The first case to move a path keeps it. A path two cases
            // both moved is one the machine is likely moving anyway,
            // and naming one case is enough to send a person looking.
            attributed
                .entry(change.path().to_string())
                .or_insert_with(|| scenario.id.clone());
        }
    }
    Ok(attributed)
}

/// The two marks and what moved between them. An idle window puts them
/// five minutes apart; a busy one brackets the catalog run instead.
fn read_the_window(
    contracts: &crate::contract::Contracts,
    niwa: &Path,
    running: &vm::drive::Running,
    user: &str,
    host: &str,
    churn: crate::machine::Churn,
    busy: bool,
) -> Result<Vec<String>, String> {
    let guest = crate::machine::Guest {
        vm: running.name.clone(),
        host: host.to_string(),
        key: running.key.clone(),
        home: PathBuf::from("/Users").join(user),
        payload: PathBuf::from(crate::real::SHARE),
        churn,
        // A harvest runs no scenario and installs nothing: what it
        // reads is the machine moving on its own.
        release: None,
    };
    let machine = crate::machine::Machine::new(
        "churn",
        contracts,
        Vec::new(),
        niwa,
        &[],
        crate::machine::World::Real,
        crate::machine::Standing::Guest(guest.clone()),
    )?;
    let before = machine.mark()?;
    let attributed = window(
        niwa,
        contracts,
        busy,
        &|_| crate::machine::Standing::Guest(guest.clone()),
        &machine,
        &|| vm::drive::asked(host, &running.key, "zsh -lc true").map(|_| ()),
    )?;
    let after = machine.mark()?;
    Ok(spoken(
        &crate::laws::snapshot::diff(&before.held, &after.held),
        &attributed,
    ))
}
