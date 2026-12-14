//! Walk one scenario's steps against its throwaway machines.

use std::path::{Path, PathBuf};

use crate::contract::Contracts;
use crate::inventory::{Behaving, Call, Violation};
use crate::laws::snapshot;
use crate::laws::{Cited, Judgment, Law};
use crate::machine::{DETACH_FAILED, Ground, Machine, Standing, Unbuilt, World};
use crate::probe::Mark;
use crate::report::{Failure, Origin, Trouble};
use crate::scenario::{Installing, RunOptions, Scenario, Screen, Step};
use crate::spawn;

/// What one scenario came to.
pub enum Verdict {
    /// Every machine of the scenario, with the laws that judged it.
    Green(Vec<Judged>),
    Red(Red),
}

/// The laws that judged one machine, each with the rows that judgment
/// read.
pub struct Judged {
    /// The name the scenario gave the machine, when it gave one.
    pub machine: Option<String>,
    pub laws: Vec<Cited>,
}

/// A scenario that failed, and whether a fresh machine may judge it
/// again.
pub struct Red {
    pub rendered: String,
    /// A judgment never retries: what it read is a judgment about
    /// niwa, and reading it twice would turn a real failure into a
    /// coin toss. The machine and the connection to it may simply
    /// have been unlucky, and those are judged again once.
    pub may_retry: bool,
}

impl Verdict {
    const fn red(rendered: String) -> Self {
        Self::Red(Red {
            rendered,
            may_retry: true,
        })
    }

    /// A failure, as the trouble behind it says it is to be taken.
    const fn from(origin: Origin, rendered: String) -> Self {
        match origin {
            Origin::Niwa => Self::judged(rendered),
            Origin::Machine => Self::red(rendered),
        }
    }

    /// A guest that never came up. It is the machine and not niwa,
    /// so a second one may say something else.
    pub fn unbooted(id: &str, source: &Path, happened: &str) -> Self {
        Self::red(
            Failure {
                id: id.to_string(),
                doing: "booting the guest this scenario runs on".to_string(),
                trouble: Trouble::plain(
                    happened.to_string(),
                    "a real-world scenario runs on a clone of the image its base state pins"
                        .to_string(),
                ),
                source: source.to_path_buf(),
                machine: None,
            }
            .render(),
        )
    }

    /// A failure no second machine may overturn.
    const fn judged(rendered: String) -> Self {
        Self::Red(Red {
            rendered,
            may_retry: false,
        })
    }
}

/// Run every step in order, on the one machine somebody else stood up
/// for this scenario: a guest or a slot. A scenario that fails keeps
/// its machine, so the state that produced the failure is still there
/// to read.
pub fn scenario(
    scenario: &Scenario,
    source: &Path,
    niwa: &Path,
    contracts: &Contracts,
    world: World,
    standing: Standing,
) -> Verdict {
    let behaviors = match prepared(scenario, source, contracts, world) {
        Ok(behaviors) => behaviors,
        Err(verdict) => return verdict,
    };
    match Machine::new(
        contracts,
        behaviors.clone(),
        niwa,
        &scenario.knobs,
        world,
        standing,
    ) {
        Ok(machine) => walk(
            scenario,
            source,
            Stand {
                ground: None,
                seats: vec![(None, machine)],
            },
            &behaviors,
            contracts,
        ),
        Err(happened) => Verdict::red(unbuilt(
            &scenario.id,
            source,
            "building the machine",
            happened,
        )),
    }
}

/// Run every step in order, on stub machines of this scenario's own:
/// one per machine it declares, or one with no name, on a ground made
/// for it. A scenario that fails keeps the whole ground, so every
/// machine that produced the failure is still there to read.
pub fn stub(scenario: &Scenario, source: &Path, niwa: &Path, contracts: &Contracts) -> Verdict {
    let behaviors = match prepared(scenario, source, contracts, World::Stub) {
        Ok(behaviors) => behaviors,
        Err(verdict) => return verdict,
    };
    let unmade = |happened: Unbuilt| {
        Verdict::red(unbuilt(
            &scenario.id,
            source,
            "building the machine",
            happened,
        ))
    };
    let ground = match Ground::new(&scenario.id) {
        Ok(ground) => ground,
        Err(happened) => return unmade(happened.into()),
    };
    let names: Vec<Option<&str>> = if scenario.machines.is_empty() {
        vec![None]
    } else {
        scenario
            .machines
            .iter()
            .map(|name| Some(name.as_str()))
            .collect()
    };
    let mut seats = Vec::new();
    for (place, name) in names.into_iter().enumerate() {
        match Machine::new(
            contracts,
            behaviors.clone(),
            niwa,
            &scenario.knobs,
            World::Stub,
            Standing::Own(ground.plot(name, place)),
        ) {
            Ok(machine) => seats.push((name.map(ToString::to_string), machine)),
            Err(happened) => return unmade(happened),
        }
    }
    walk(
        scenario,
        source,
        Stand {
            ground: Some(ground),
            seats,
        },
        &behaviors,
        contracts,
    )
}

/// What a scenario's world asks of its machines, or the verdict that
/// stops it before anything is built.
fn prepared(
    scenario: &Scenario,
    source: &Path,
    contracts: &Contracts,
    world: World,
) -> Result<Vec<Behaving>, Verdict> {
    if let Some((doing, trouble)) = unrunnable(scenario, contracts, world) {
        return Err(Verdict::judged(
            Failure {
                id: scenario.id.clone(),
                doing,
                trouble,
                source: source.to_path_buf(),
                machine: None,
            }
            .render(),
        ));
    }
    contracts.behaviors(&scenario.wounds).map_err(|happened| {
        Verdict::judged(unbuilt(
            &scenario.id,
            source,
            "building the machine",
            happened.into(),
        ))
    })
}

/// One failure that stopped a scenario before or between its steps,
/// rendered. `doing` is what the runner was at when it stopped: a
/// machine that would not build, or one already built that would not
/// answer.
fn unbuilt(id: &str, source: &Path, doing: &str, happened: Unbuilt) -> String {
    Failure {
        id: id.to_string(),
        doing: doing.to_string(),
        trouble: Trouble {
            next: happened.next,
            ..Trouble::plain(
                happened.happened,
                "every scenario runs on a machine of its own that it may throw away".to_string(),
            )
        },
        source: source.to_path_buf(),
        machine: None,
    }
    .render()
}

/// A scenario's machines, built and not yet read, and the ground the
/// stub ones stand on.
struct Stand {
    ground: Option<Ground>,
    /// Each machine, with the name the scenario gave it.
    seats: Vec<(Option<String>, Machine)>,
}

/// One machine of a scenario, and what the walk read of it.
struct Seat {
    name: Option<String>,
    machine: Machine,
    /// `marks[n]` is the machine as step n left it, and `marks[0]` as
    /// it stood before the first step. Every law is a diff between two
    /// of them.
    marks: Vec<Mark>,
    /// The operating system's own side of the mark taken last. A step
    /// that only asks the machine questions is held against it: what
    /// the frozen list names moved because the image moves it, and
    /// anything else moved for a reason nobody wrote down.
    churned: Mark,
    /// What `Machine::corner` read: the ledger, the control directory,
    /// the payload and the temporary directory. It is the reading after
    /// this machine's own last step, or after the last step elsewhere,
    /// whichever came later. A scenario with one machine leaves it
    /// empty, because there is no other machine to hold it against.
    corner: Mark,
}

impl Seat {
    /// How a report names the machine: by name when the scenario named
    /// it, and not at all when it is the only one.
    fn spoken(&self) -> String {
        self.name
            .as_ref()
            .map_or_else(String::new, |name| format!("on {name} · "))
    }
}

/// Leave the ground standing, and say where a person finds the machine
/// a failure is about.
///
/// A stub scenario keeps its whole ground, every machine on it, so the
/// ground is the place named, with the machine the failure is about
/// when the scenario gave it a name.
fn kept(ground: Option<Ground>, seats: Vec<Seat>, at: usize) -> String {
    let seat = seats.into_iter().nth(at);
    match ground {
        Some(ground) => {
            let place = ground.keep();
            match seat.and_then(|seat| seat.name) {
                Some(name) => format!("{place} ({name})"),
                None => place,
            }
        }
        None => seat.map_or_else(String::new, |seat| seat.machine.keep()),
    }
}

/// Each machine, with the reading taken before the first step.
fn seated(built: Vec<(Option<String>, Machine)>) -> Result<Vec<Seat>, String> {
    let alone = built.len() == 1;
    built
        .into_iter()
        .map(|(name, machine)| {
            let opening = machine.mark()?;
            let corner = if alone {
                Mark::new()
            } else {
                machine.corner()?
            };
            Ok(Seat {
                name,
                machine,
                marks: vec![opening.held],
                churned: opening.churn,
                corner,
            })
        })
        .collect()
}

/// Every step in order, each on the machine it names, then the
/// ledgers, then the laws.
fn walk(
    scenario: &Scenario,
    source: &Path,
    stand: Stand,
    declared: &[Behaving],
    contracts: &Contracts,
) -> Verdict {
    let Stand { ground, seats } = stand;
    let mut seats = match seated(seats) {
        Ok(seats) => seats,
        // The machines are built by now; this mark is the runner
        // reading them, so a failure here is a read and not a build.
        Err(happened) => {
            return Verdict::red(unbuilt(
                &scenario.id,
                source,
                "reading the machine",
                happened.into(),
            ));
        }
    };
    // What each step printed, for the laws that read a verb's own
    // screen. `screens[n]` belongs to step n + 1, and a step that
    // printed nothing holds nothing.
    let mut screens: Vec<Option<String>> = Vec::new();
    for (index, (step, &at)) in scenario.steps.iter().zip(&scenario.on).enumerate() {
        let seat = &seats[at];
        let machine = &seat.machine;
        let outcome = machine
            .at_step(index + 1, killed_after(step), step.is_hand())
            .map_err(|happened| Trouble::plain(happened, "the shim reads the step".to_string()))
            .and_then(|()| perform(step, machine, &scenario.id, contracts, index + 1));
        let taken = machine.mark();
        let (printed, refused) = match outcome {
            Ok(printed) => (printed, None),
            Err(trouble) => (None, Some(trouble)),
        };
        let (elsewhere, reached) = match untouched(&seats, at, index + 1) {
            Ok(elsewhere) => (elsewhere, None),
            Err(trouble) => (Vec::new(), Some(trouble)),
        };
        // A refusal comes first: a step that failed because a tool
        // answered nothing would otherwise report the exit code and
        // bury the reason for it.
        let trouble = violated(machine)
            .or(refused)
            .or_else(|| {
                taken.as_ref().err().map(|happened| {
                    Trouble::plain(
                        happened.clone(),
                        "the machine can be read after every step".to_string(),
                    )
                })
            })
            .or_else(|| {
                unlisted(
                    machine,
                    step,
                    seat.marks.last()?,
                    &seat.churned,
                    taken.as_ref().ok()?,
                )
            })
            .or(reached);
        if let Some(trouble) = trouble {
            let origin = trouble.origin;
            record(
                machine,
                source,
                &seat.marks,
                taken.as_ref().ok().map(|after| &after.held),
                &[],
                None,
            );
            let doing = format!("step {} · {}{}", index + 1, seat.spoken(), spoken(step));
            return Verdict::from(
                origin,
                Failure {
                    id: scenario.id.clone(),
                    doing,
                    trouble,
                    source: source.to_path_buf(),
                    machine: Some(kept(ground, seats, at)),
                }
                .render(),
            );
        }
        screens.push(printed);
        let Ok(after) = taken else { continue };
        for (other, held, corner) in elsewhere {
            seats[other].marks.extend(held);
            seats[other].corner = corner;
        }
        seats[at].marks.push(after.held);
        seats[at].churned = after.churn;
    }
    let unproven = seats.iter().enumerate().find_map(|(at, seat)| {
        unproved(&seat.machine, declared, contracts, &scenario.id).map(|found| (at, found))
    });
    if let Some((at, (doing, trouble))) = unproven {
        let seat = &seats[at];
        record(&seat.machine, source, &seat.marks, None, &[], None);
        let doing = format!("{}{doing}", seat.spoken());
        return Verdict::judged(
            Failure {
                id: scenario.id.clone(),
                doing,
                trouble,
                source: source.to_path_buf(),
                machine: Some(kept(ground, seats, at)),
            }
            .render(),
        );
    }
    lawful(scenario, source, ground, seats, &screens)
}

/// A fresh reading of every machine but the one at `at`, which step
/// `number` just ran on, or the trouble of the first one that changed
/// while it ran. The machine at `at` gets a fresh corner, with no mark:
/// the walk takes that one itself.
///
/// The machines of a scenario stand side by side on one ground, so a
/// hand step can reach another machine's places through the remotes'
/// parent. A law reads two steps of one machine as adjacent when only
/// steps elsewhere stand between them, which is true only while those
/// steps leave it alone. So every other machine is read again after
/// every step: its four places as its mark reads them, and everything
/// else under its root as its corner reads it. One that moved fails
/// the step.
///
/// Two readings cannot say who made a change. A process an earlier
/// step started on that machine and left running writes into it as
/// well, so the report says the machine changed while the step ran and
/// not that the step changed it. A change made and undone inside one
/// step reads as no change. A scenario with one machine has no other
/// to read.
fn untouched(
    seats: &[Seat],
    at: usize,
    number: usize,
) -> Result<Vec<(usize, Option<Mark>, Mark)>, Trouble> {
    if seats.len() == 1 {
        return Ok(Vec::new());
    }
    let here = seats[at].name.as_deref().unwrap_or("another machine");
    let mut read = Vec::new();
    for (other, seat) in seats.iter().enumerate() {
        let name = seat.name.as_deref().unwrap_or("another machine");
        let unread = |happened: String| {
            Trouble::plain(
                format!("{name} could not be read: {happened}"),
                "every machine of the scenario can be read after every step".to_string(),
            )
        };
        let corner = seat.machine.corner().map_err(unread)?;
        if other == at {
            read.push((other, None, corner));
            continue;
        }
        let now = seat.machine.mark().map_err(unread)?;
        let mut moved = seat
            .marks
            .last()
            .map(|before| snapshot::diff(before, &now.held))
            .unwrap_or_default();
        moved.extend(snapshot::diff(&seat.corner, &corner));
        if !moved.is_empty() {
            let changes: Vec<String> = moved.iter().map(snapshot::Change::spoken).collect();
            return Err(Trouble {
                happened: format!(
                    "{name} changed while step {number} ran on {here}: {}",
                    changes.join(", ")
                ),
                expected: "nothing under a machine's root changes while a step runs on another \
                           machine"
                    .to_string(),
                seen: None,
                next: Some(format!(
                    "move a step that writes there into on \"{name}\", or reach {name} \
                     through the remotes; end a process a step left running on {name} \
                     inside that step"
                )),
                origin: Origin::Niwa,
            });
        }
        read.push((other, Some(now.held), corner));
    }
    Ok(read)
}

/// What the ledger says about a scenario that got through its steps,
/// and what the runner was doing when it found out.
///
/// Neither can be asked before the last step: a behavior fires when a
/// verb reaches it, and the tool has to answer before anything can
/// say what was asked of it.
fn unproved(
    machine: &Machine,
    declared: &[Behaving],
    contracts: &Contracts,
    id: &str,
) -> Option<(String, Trouble)> {
    // A world that wounded nothing is a scenario proving whatever it
    // would have proved anyway, and saying so on a green line. A ledger
    // that could not be read is a Trouble, not an empty one that reads
    // as a world where every wound stayed quiet.
    let held = match machine.ledger() {
        Ok(held) => held,
        Err(happened) => {
            return Some((
                "reading the call ledger".to_string(),
                Trouble::plain(
                    happened,
                    "the machine answers for the calls niwa made on it".to_string(),
                ),
            ));
        }
    };
    if let Some(trouble) = unfired(&held, declared) {
        return Some(("the world this scenario declared".to_string(), trouble));
    }
    unheld(machine, contracts, id).map(|trouble| {
        (
            "the calls this scenario's machine answered".to_string(),
            trouble,
        )
    })
}

/// A path that moved under a step which moved nothing.
///
/// A step that only asks the machine questions runs no verb and no
/// command, so the only thing that can move the machine under one is
/// the machine itself. What an image moves on its own is harvested
/// and frozen, and the mark keeps that side apart. What is left moved
/// for a reason nobody wrote down, and it is red rather than a law's
/// to trip over later: a law that met it would report the operating
/// system's work as niwa's.
///
/// It is never judged again. A machine that moves under a law is a
/// fact about the image and not a flake, so a second guest of the
/// same image would move it too.
fn unlisted(
    machine: &Machine,
    step: &Step,
    before: &Mark,
    churned: &Mark,
    after: &crate::machine::Split,
) -> Option<Trouble> {
    // A stub machine has an operating system above it and none of its
    // own, so nothing on it moves that the runner did not move.
    let churn = machine.churn()?;
    if !step.asks() {
        return None;
    }
    let moved = snapshot::diff(before, &after.held);
    let first = moved.first()?;
    let listed = snapshot::diff(churned, &after.churn).len();
    let file = format!("{}/{}.luau", crate::churn::DIRECTORY, churn.file);
    Some(Trouble {
        happened: format!(
            "{} moved under a step that only asks the machine questions, and {file} does not name \
             it (it named {listed} other{} that moved)",
            first.spoken(),
            if listed == 1 { "" } else { "s" }
        ),
        expected: "the only thing that moves a machine under such a step is the machine itself, \
                   and what an image moves on its own is frozen"
            .to_string(),
        seen: None,
        next: Some(format!(
            "read what moves that path, then name it and its mechanism in {file}, or find what \
             niwa left running"
        )),
        origin: Origin::Niwa,
    })
}

/// What stops this scenario before its machine is built, and what the
/// runner was doing when it found out.
///
/// Every one of them is read from the file alone. A scenario that
/// cannot prove what it says must not build a machine and run on it:
/// the green line would be the same either way.
fn unrunnable(
    scenario: &Scenario,
    contracts: &Contracts,
    world: World,
) -> Option<(String, Trouble)> {
    // A wound freezes one call and waits for the runner to let it go.
    // On a machine at the far end that rendezvous is a poll over ssh,
    // twenty milliseconds apart, and what it would measure is the
    // connection rather than niwa. The refusal is here rather than at
    // the call, so nothing boots for it.
    if world == World::Real
        && scenario
            .steps
            .iter()
            .any(|step| killed_after(step).is_some())
    {
        return Some((
            "reading the wounds this scenario declares".to_string(),
            Trouble::plain(
                "the scenario kills a run after a call, and the world is real".to_string(),
                "a wound is the stub world's; the rendezvous it needs is a poll over ssh"
                    .to_string(),
            ),
        ));
    }
    // A snapshot holds a whole screen, and a screen from a real
    // machine carries that machine's own home and package prefix
    // rather than a sandbox's spelling. A scenario that named one
    // here would print a green line for a screen nothing compared.
    if world == World::Real
        && let Some(name) = scenario.steps.iter().find_map(snapshotted)
    {
        return Some((
            "reading the screens this scenario pins".to_string(),
            Trouble::plain(
                format!("the scenario holds a run against snapshot {name}, and the world is real"),
                "a snapshot is the stub world's; a real machine's screen is read by its needles \
                 with contains and lacks"
                    .to_string(),
            ),
        ));
    }
    // A query that can never match asserts nothing, and nothing about
    // the run would show it.
    if let Some(refusal) = unmatchable(&scenario.steps, contracts) {
        return Some((
            "reading the calls this scenario queries".to_string(),
            Trouble::plain(
                refusal,
                "every pattern starts with a tool named in drills/contracts".to_string(),
            ),
        ));
    }
    // What a config hands to the shell decides whether the ledger can
    // be read at all.
    let spawned: Vec<&str> = contracts.spawned().collect();
    let interior: Vec<&str> = contracts.interior().collect();
    if let Some(trouble) = crate::guard::unsound(&scenario.steps, &spawned, &interior) {
        return Some((
            "reading the commands this scenario's config runs".to_string(),
            trouble,
        ));
    }
    // A knob no contract names is a variable niwa never reads, set in
    // silence.
    let named: Vec<&str> = contracts.knobs().map(|knob| knob.name.as_str()).collect();
    let unread = scenario
        .knobs
        .iter()
        .find(|(name, _)| !named.contains(&name.as_str()))?;
    Some((
        "reading the knobs this scenario sets".to_string(),
        Trouble::plain(
            format!("the scenario sets {}, and no contract names it", unread.0),
            "every knob is named in drills/contracts/knobs.luau with the niwa code that reads it"
                .to_string(),
        ),
    ))
}

/// The snapshot this step holds its screen against, if it holds one.
const fn snapshotted(step: &Step) -> Option<&String> {
    match step {
        Step::Run { options, .. } => options.snapshot.as_ref(),
        _ => None,
    }
}

/// The first query whose pattern names no tool the machines answer
/// for.
fn unmatchable(steps: &[Step], contracts: &Contracts) -> Option<String> {
    let tools = contracts.tools();
    steps.iter().find_map(|step| {
        let Step::Calls { pattern, check } = step else {
            return None;
        };
        crate::calls::unknown(pattern.as_deref(), check, tools)
    })
}

/// The law pass: every scenario that got through its steps is held to
/// what every machine owes, machine by machine, and the green line
/// names the laws that judged each one.
///
/// Each machine is judged over its own readings, and the steps another
/// machine ran stand in its steps as steps elsewhere. A law holds for
/// the scenario when it held on some machine and was violated on none,
/// and a violation names the machine it was found on.
fn lawful(
    scenario: &Scenario,
    source: &Path,
    ground: Option<Ground>,
    seats: Vec<Seat>,
    screens: &[Option<String>],
) -> Verdict {
    let broke = |trouble: Trouble, machine: String| {
        Failure {
            id: scenario.id.clone(),
            doing: "the laws, after the last step".to_string(),
            trouble,
            source: source.to_path_buf(),
            machine: Some(machine),
        }
        .render()
    };
    let judged = match judged(scenario, &seats, screens) {
        Ok(judged) => judged,
        Err((at, trouble)) => {
            let seat = &seats[at];
            record(&seat.machine, source, &seat.marks, None, &[], None);
            let trouble = Trouble {
                happened: format!("{}{}", seat.spoken(), trouble.happened),
                ..trouble
            };
            return Verdict::judged(broke(trouble, kept(ground, seats, at)));
        }
    };
    let violated: Vec<String> = seats
        .iter()
        .zip(&judged)
        .flat_map(|(seat, verdicts)| {
            verdicts
                .laws
                .iter()
                .filter_map(move |(law, judgment)| match &judgment.verdict {
                    crate::laws::Verdict::Violated(what) => {
                        Some(format!("{} · {}{what}", law.id, seat.spoken()))
                    }
                    _ => None,
                })
        })
        .collect();
    let first = seats.iter().zip(&judged).position(|(_, verdicts)| {
        verdicts
            .laws
            .iter()
            .any(|(_, judgment)| matches!(judgment.verdict, crate::laws::Verdict::Violated(_)))
    });
    let Some(first) = first else {
        return Verdict::Green(
            seats
                .iter()
                .zip(&judged)
                .map(|(seat, verdicts)| Judged {
                    machine: seat.name.clone(),
                    laws: verdicts
                        .laws
                        .iter()
                        .filter(|(_, judgment)| {
                            matches!(judgment.verdict, crate::laws::Verdict::Held)
                        })
                        .map(|(law, judgment)| (*law, judgment.rows))
                        .collect(),
                })
                .collect(),
        );
    };
    for (seat, verdicts) in seats.iter().zip(&judged) {
        record(
            &seat.machine,
            source,
            &seat.marks,
            None,
            &verdicts.injected,
            Some(&verdicts.laws),
        );
    }
    let read = format!(
        "read {}",
        seats[first].machine.control().join("laws").display()
    );
    Verdict::judged(broke(
        Trouble {
            origin: Origin::Niwa,
            happened: violated.join("; "),
            expected: "every law holds on a machine every step passed on".to_string(),
            seen: None,
            next: Some(read),
        },
        kept(ground, seats, first),
    ))
}

/// The law pass on each machine in turn, or the machine it could not
/// be run on and why.
fn judged(
    scenario: &Scenario,
    seats: &[Seat],
    screens: &[Option<String>],
) -> Result<Vec<crate::laws::Verdicts>, (usize, Trouble)> {
    seats
        .iter()
        .enumerate()
        .map(|(at, seat)| {
            let elsewhere: Vec<usize> = scenario
                .on
                .iter()
                .enumerate()
                .filter(|(_, on)| **on != at)
                .map(|(step, _)| step + 1)
                .collect();
            crate::laws::judge(
                &seat.machine,
                &scenario.steps,
                &elsewhere,
                &seat.marks,
                screens,
            )
            .map_err(|trouble| (at, trouble))
        })
        .collect()
}

/// What the machine went through, left on the machine a failure
/// keeps. A person reading a kept sandbox has the steps' own reports
/// on screen and nothing that says what moved underneath them.
///
/// It is written best effort: a diff that could not be written must
/// never stand in for the failure that called for it.
///
/// `also` is the mark of a step that failed, which is not in `marks`
/// because the step never finished. `judged` is there when the laws
/// ran, and never when a step is what failed.
///
/// `injected` is what the law pass's own verbs left behind, in the
/// order it ran them. Each one is diffed from the machine before it,
/// so a law an injected verb violated has its cause in this file and
/// not only in the one line the report gives it.
///
/// The scenario file goes onto the machine too. A generated case
/// lives under `target/`, which the next `cargo clean` takes away,
/// and a kept machine has to hold the case that made it.
fn record(
    machine: &Machine,
    source: &Path,
    marks: &[Mark],
    also: Option<&Mark>,
    injected: &[(&'static str, Mark)],
    judged: Option<&[(&'static Law, Judgment)]>,
) {
    use std::fmt::Write as _;
    // A report spells the source the way a person would retype it,
    // which is from the repository root. An absolute path joins to
    // itself, so a replayed file from anywhere else reads the same.
    if let Ok(held) = std::fs::read(Path::new(crate::REPO).join(source)) {
        let _ = machine.send(&held, &machine.control().join("scenario.luau"));
    }
    let laws = machine.control().join("laws");
    if let (Some(first), Some(ending)) = (marks.first(), also.or_else(|| marks.last())) {
        let mut rendered = snapshot::render(&snapshot::diff(first, ending));
        let mut previous = ending;
        for (verb, after) in injected {
            let _ = write!(
                rendered,
                "· then {verb}\n{}",
                snapshot::render(&snapshot::diff(previous, after))
            );
            previous = after;
        }
        let _ = machine.send(rendered.as_bytes(), &laws.join("diff.txt"));
    }
    if let Some(judged) = judged {
        let _ = machine.send(
            crate::laws::verdicts(judged).as_bytes(),
            &laws.join("verdict.txt"),
        );
    }
}

/// Every behavior a scenario declared has to have taken a call.
///
/// The shim writes the behavior into the call ledger before it acts,
/// so a behavior that never answers is still recorded as having
/// fired. One that is missing means the entries the verb bound were
/// never reached in that step, and the scenario passed on a world it
/// only described.
///
/// A call answers for the binding that declared it and no other. The
/// step it came on and the entry that took it are both that binding's
/// own. Two bindings spelling one behavior word are two wounds, and
/// one firing is not both of them.
fn unfired(held: &str, declared: &[Behaving]) -> Option<Trouble> {
    if declared.is_empty() {
        return None;
    }
    let mut fired: Vec<Call> = Vec::new();
    for line in held.lines() {
        // A ledger line the runner's own shim wrote that will not read
        // back is a red gate, not a firing dropped in silence: dropping
        // it could green a behavior that never fired. `calls::read`
        // takes the same stance.
        match serde_json::from_str::<Call>(line) {
            Ok(call) if call.behavior.is_some() => fired.push(call),
            Ok(_) => {}
            Err(error) => {
                return Some(Trouble::plain(
                    format!("the call ledger holds a line that is not a call: {error}"),
                    "every shim writes one whole line per call".to_string(),
                ));
            }
        }
    }
    let missing: Vec<String> = declared
        .iter()
        .filter(|held| {
            !fired.iter().any(|call| {
                call.tool == held.tool
                    && call.step == held.step
                    && call.behavior.as_deref() == Some(held.behavior.spelled())
                    && call
                        .entry
                        .as_ref()
                        .is_some_and(|entry| held.entries.contains(entry))
            })
        })
        .map(|held| {
            format!(
                "{} {} at step {}",
                held.tool,
                held.behavior.spelled(),
                held.step
            )
        })
        .collect();
    if missing.is_empty() {
        return None;
    }
    Some(Trouble {
        origin: Origin::Niwa,
        happened: format!("nothing reached {}", missing.join(", ")),
        expected: "every behavior a world declares takes at least one call".to_string(),
        seen: None,
        next: Some(
            "move the behavior's step, or run the verb that reaches those entries".to_string(),
        ),
    })
}

/// Every shape this machine's own ledger holds that no contract entry
/// answers for.
///
/// The shim refuses an invocation no contract holds while the run is
/// going, and that is exact wherever a contract is what answers. It is
/// not the only world: a machine where the real tool answers has
/// nothing to refuse at the call, and the ledger it leaves is what
/// says what was asked. So the ledger is folded into shapes here and
/// held to the check `make verify` runs over the shell drills, which
/// is the same function, so a shape that goes red in one gate cannot
/// pass the other.
fn unheld(machine: &Machine, contracts: &Contracts, id: &str) -> Option<Trouble> {
    let unread = |happened: String| {
        Some(Trouble::plain(
            happened,
            "the machine answers for the calls it was asked to make".to_string(),
        ))
    };
    let held = match machine.ledger() {
        Ok(held) => held,
        Err(happened) => return unread(happened),
    };
    let ledger = match crate::calls::read(&held) {
        Ok(ledger) => ledger,
        Err(trouble) => return Some(trouble),
    };
    // The machine's own root and home are a fresh path each run, so a
    // ledger word holding one is generalized against it the way a
    // sandbox path is.
    let varying = [
        machine.root().display().to_string(),
        machine.home().display().to_string(),
    ];
    let shapes = crate::harvest::folded(&ledger, contracts, id, &varying);
    crate::harvest::unaccounted(&shapes).map(|stray| Trouble {
        origin: Origin::Niwa,
        happened: stray.happened(),
        expected: "every tool a machine answers with is named and cited in drills/contracts"
            .to_string(),
        seen: None,
        next: Some(crate::harvest::Unaccounted::next()),
    })
}

/// Any invocation the machine's contracts did not hold.
///
/// The shim writes these and exits 121. It is niwa's grandchild, so
/// it cannot fail the scenario itself; reading the file after every
/// step is what pins a refusal to the step that caused it.
fn violated(machine: &Machine) -> Option<Trouble> {
    let held = match machine.text(&machine.control().join("violations.log")) {
        // No file is no violation. A read that failed for any other
        // reason is a Trouble of its own: a step passing over an
        // unreadable violations log would call a refused call clean.
        Ok(None) => return None,
        Ok(Some(held)) => held,
        Err(happened) => {
            return Some(Trouble::plain(
                happened,
                "a step is clean only once its violations log has been read".to_string(),
            ));
        }
    };
    let mut refused = Vec::new();
    for line in held.lines() {
        // A violations line the shim wrote that will not read back is a
        // Trouble, not a refusal dropped in silence: a step passing over
        // one would call a refused call clean.
        match serde_json::from_str::<Violation>(line) {
            Ok(violation) => refused.push(violation),
            Err(error) => {
                return Some(Trouble::plain(
                    format!("the violations log holds a line that is not a violation: {error}"),
                    "the shim writes one whole line per refused call".to_string(),
                ));
            }
        }
    }
    let mut refused = refused.into_iter();
    let first = refused.next()?;
    let more = refused.count();
    let asked = std::iter::once(first.tool.clone())
        .chain(first.argv)
        .collect::<Vec<String>>()
        .join(" ");
    let also = if more == 0 {
        String::new()
    } else {
        format!(" ({more} more are in the machine's violations.log)")
    };
    Some(Trouble {
        origin: Origin::Niwa,
        happened: format!(
            "the machine was asked for `{asked}` · {}{also}",
            first.happened
        ),
        expected: format!(
            "every call of {} a machine answers is named and cited in that file",
            first.tool
        ),
        seen: None,
        next: Some(format!(
            "run {} harvest to propose the entry, then name and cite it",
            crate::report::DRILLS
        )),
    })
}

/// The step as the scenario file writes it, so a report and the file
/// read the same.
fn spoken(step: &Step) -> String {
    match step {
        Step::Config(_) => "given.config".to_string(),
        Step::Fixture(name) => format!("given.fixture \"{name}\""),
        Step::Sh(command) => format!("sh \"{command}\""),
        Step::Install(_) => "install { … }".to_string(),
        Step::Run { command, .. } => format!("run \"{}\"", command.join(" ")),
        Step::File { path, present } => format!(
            "expect.file(\"{path}\"):{}()",
            if *present { "exists" } else { "absent" }
        ),
        Step::Dir { path } => format!("expect.file(\"{path}\"):dir()"),
        Step::Text { path, needle, held } => format!(
            "expect.file(\"{path}\"):{}(\"{needle}\")",
            if *held { "contains" } else { "lacks" }
        ),
        Step::Tree { path, needle, held } => format!(
            "expect.tree(\"{path}\"):{}(\"{needle}\")",
            if *held { "holds" } else { "lacks" }
        ),
        Step::Mode { path, mode } => format!("expect.file(\"{path}\"):mode(\"{mode}\")"),
        Step::Calls { pattern, check } => check.spoken(pattern.as_deref()),
    }
}

/// The call this step is killed after, when it is a run that carries
/// a wound. The runner arms the machine before the step rather than
/// inside the spawn, so the numbers a run's calls take start at one
/// for that run and no other.
const fn killed_after(step: &Step) -> Option<u32> {
    match step {
        Step::Run { options, .. } => options.kill,
        _ => None,
    }
}

/// One step, and what it printed. Only a run prints.
fn perform(
    step: &Step,
    machine: &Machine,
    id: &str,
    contracts: &Contracts,
    at: usize,
) -> Result<Option<String>, Trouble> {
    match step {
        Step::Config(source) => write_config(machine, source).map(|()| None),
        Step::Fixture(name) => lay_fixture(machine, name).map(|()| None),
        Step::Sh(command) => hand(machine, command, contracts).map(|()| None),
        Step::Install(options) => install(machine, options).map(Some),
        Step::Run { command, options } => run(machine, command, options, id, at).map(Some),
        Step::File { path, present } => assert_file(machine, path, *present).map(|()| None),
        Step::Dir { path } => assert_dir(machine, path).map(|()| None),
        Step::Text { path, needle, held } => {
            assert_text(machine, path, needle, *held).map(|()| None)
        }
        Step::Tree { path, needle, held } => {
            assert_tree(machine, path, needle, *held).map(|()| None)
        }
        Step::Mode { path, mode } => assert_mode(machine, path, mode).map(|()| None),
        Step::Calls { pattern, check } => {
            crate::calls::assert(machine, pattern.as_deref(), check).map(|()| None)
        }
    }
}

/// The scenario's own hand on the machine.
///
/// It runs on pipes and reads nothing: a command that waited for input
/// would hold the whole scenario until its deadline, and no step of a
/// scenario is there to be answered.
fn hand(machine: &Machine, command: &str, contracts: &Contracts) -> Result<(), Trouble> {
    let transcript = spawn::grouped(machine.shell(command), machine.deadlines().hand)?;
    if transcript.code != 0 {
        return Err(Trouble {
            origin: Origin::Machine,
            happened: format!("it exited {}", transcript.code),
            expected: "a command the scenario runs by hand succeeds".to_string(),
            seen: Some(transcript.text),
            next: None,
        });
    }
    let spawned: Vec<&str> = contracts.spawned().collect();
    let interior: Vec<&str> = contracts.interior().collect();
    rescan(machine, &spawned, &interior).map_or(Ok(()), Err)
}

/// The guard again, over the config as the machine now holds it.
///
/// The load-time scan reads the `given.config` sources the file spells
/// out. A hand command can write the config too, and a module beside
/// `init.luau` as well as `init.luau` itself, so the guard runs once
/// more after every one of them over every `.luau` file under
/// `~/.config/niwa`. niwa follows a link there and this walk does not,
/// so a link anywhere under that directory is a Trouble. It is read off
/// the machine through the transport, never off the host: on a guest
/// the home is `/Users/<user>`, and reading that path on the runner's
/// own disk would read the person's real config. A machine with no
/// config yet has nothing to read; a config that could not be read is a
/// Trouble.
///
/// Two configs niwa reads are not read here. A module `niwa.use`
/// fetched lives in niwa's data directory, outside `~/.config/niwa`.
/// A config file a `run` step's verb writes is read only when a later
/// hand step brings the guard round again, and never before that verb
/// reads it.
fn rescan(machine: &Machine, spawned: &[&str], interior: &[&str]) -> Option<Trouble> {
    let unread = |happened: String| {
        Some(Trouble::plain(
            happened,
            "the guard reads the config niwa will read".to_string(),
        ))
    };
    let files = match machine.files(&machine.home().join(".config/niwa")) {
        Ok(files) => files,
        Err(happened) => return unread(happened),
    };
    for path in files
        .iter()
        .filter(|path| path.extension().is_some_and(|held| held == "luau"))
    {
        match machine.text(path) {
            Ok(None) => {}
            Ok(Some(source)) => {
                if let Some(trouble) = crate::guard::refused(&source, spawned, interior) {
                    return Some(trouble);
                }
            }
            Err(happened) => return unread(happened),
        }
    }
    None
}

/// The installer, from the payload, the way a person runs it.
///
/// The script is the repository's own copy and never a second one:
/// what a scenario proves about day one has to be what a person
/// downloads. It goes onto the machine through the transport, so the
/// same step lands the same file whether the machine is a directory
/// here or a guest at the far end of an ssh connection.
fn install(machine: &Machine, options: &Installing) -> Result<String, Trouble> {
    let unread = |happened: String| {
        Trouble::plain(
            happened,
            "the scenario runs the installer this repository ships".to_string(),
        )
    };
    let source = std::fs::read(Path::new(crate::REPO).join(INSTALLER))
        .map_err(|error| unread(format!("{INSTALLER} could not be read: {error}")))?;
    let script = machine.payload().join(INSTALLER);
    machine.send(&source, &script).map_err(unread)?;

    let (base, served) = match options.base.as_deref() {
        Some(SERVED) => {
            let release = machine.release().ok_or_else(|| {
                Trouble::plain(
                    format!("the step installs {SERVED}, and this run serves no release"),
                    "the release a run serves is built from the binary under test, which is the \
                     real world's own"
                        .to_string(),
                )
            })?;
            (Some(release.base.clone()), Some(release.version.clone()))
        }
        held => (held.map(ToString::to_string), None),
    };
    let mut knobs = Vec::new();
    // A scenario that installs the release this run serves and names
    // no version installs the version that run built. Naming one
    // would be a number to move by hand every time the tree's own
    // moves.
    for (name, value) in [
        ("NIWA_VERSION", options.version.clone().or(served)),
        ("NIWA_RELEASE_BASE", base),
    ] {
        if let Some(value) = value {
            knobs.push((name.to_string(), value));
        }
    }
    let args: Vec<String> = options
        .args
        .iter()
        .map(|arg| homed_arg(machine, arg))
        .collect();
    let install = machine.deadlines().install;
    let transcript = match &options.screen {
        Screen::Terminal(turns) => spawn::converse(
            machine.script(&script, &args, &knobs, false),
            turns,
            install,
        )?,
        // Pipes are what `curl | sh` gives a person with no terminal
        // behind it, and in CI. The session is dropped so the
        // installer meets that and not the terminal the runner was
        // started from.
        Screen::Piped => {
            let ran = spawn::grouped(machine.script(&script, &args, &knobs, true), install)?;
            if ran.code == DETACH_FAILED {
                return Err(Trouble {
                    origin: Origin::Machine,
                    happened: "the runner could not start the installer in a session of its own"
                        .to_string(),
                    expected: "a piped installer runs with no controlling terminal".to_string(),
                    seen: Some(ran.text),
                    next: None,
                });
            }
            ran
        }
    };
    showed(machine, &transcript.text, &options.contains, &options.lacks)?;
    if transcript.code == options.exit {
        return Ok(transcript.text);
    }
    Err(Trouble {
        origin: Origin::Machine,
        happened: format!("the installer exited {}", transcript.code),
        expected: format!("the scenario expects exit {}", options.exit),
        seen: Some(transcript.text),
        next: None,
    })
}

/// One installer argument with a leading `~/` written as the machine's
/// home. A shell expands `~` only at the start of a word, and so does a
/// path in an assertion, so a `~/` anywhere else reaches the installer
/// as written.
fn homed_arg(machine: &Machine, arg: &str) -> String {
    arg.strip_prefix("~/").map_or_else(
        || arg.to_string(),
        |rest| machine.home().join(rest).display().to_string(),
    )
}

/// The installer, from the repository root. It is the only copy.
const INSTALLER: &str = "install.sh";

/// What a scenario writes for `base` when it means the release this
/// run serves.
///
/// The address holds the port the run took, so it is the one thing
/// about the fetch a scenario cannot spell for itself. Every other
/// base is a URL, written out, and reached as written.
const SERVED: &str = "drills:release";

fn write_config(machine: &Machine, source: &str) -> Result<(), Trouble> {
    machine
        .send(
            source.as_bytes(),
            &machine.home().join(".config/niwa/init.luau"),
        )
        .map_err(|happened| {
            Trouble::plain(
                happened,
                "the config lands at ~/.config/niwa/init.luau".to_string(),
            )
        })
}

/// A whole config tree, laid file by file as the machine's config.
///
/// It goes through the transport, the way a `given.config` does, so
/// the same step lands the same tree on any machine.
fn lay_fixture(machine: &Machine, name: &str) -> Result<(), Trouble> {
    let unlaid = |happened: String| {
        Trouble::plain(
            happened,
            format!(
                "the fixture lands at ~/.config/niwa from {}/{name}",
                crate::scenario::FIXTURES
            ),
        )
    };
    let config = machine.home().join(".config/niwa");
    for (inside, text) in crate::scenario::fixture(name).map_err(unlaid)? {
        machine
            .send(text.as_bytes(), &config.join(inside))
            .map_err(unlaid)?;
    }
    Ok(())
}

fn run(
    machine: &Machine,
    command: &[String],
    options: &RunOptions,
    id: &str,
    at: usize,
) -> Result<String, Trouble> {
    let mut spawned = machine.command();
    spawned.args(&command[1..]);
    let deadline = options.deadline.unwrap_or_else(|| machine.deadlines().run);
    if let Some(allowed) = options.kill {
        // A killed run never ends on its own, so there is no exit code
        // to hold it to and no whole screen to hold against a snapshot.
        // What it leaves on the machine is the only thing it says.
        let printed = spawn::wounded(spawned, deadline, &machine.control())?;
        let held = machine.ledger().map_err(|happened| {
            Trouble::plain(
                happened,
                "a wounded run is judged on the calls its ledger holds".to_string(),
            )
        })?;
        wounded_where_it_says(&held, &machine.control(), at, allowed)?;
        return Ok(printed);
    }
    let transcript = match &options.screen {
        Screen::Terminal(turns) => spawn::converse(spawned, turns, deadline)?,
        Screen::Piped => spawn::piped(spawned, options.stdin.as_deref(), deadline)?,
    };
    // A screen from a real machine carries that machine's own home
    // and its own package prefix, which no snapshot can spell, and a
    // scenario that pinned one in the real world is refused before it
    // gets here.
    if let Some(name) = &options.snapshot {
        compare(id, name, machine, &transcript.text)?;
    }
    showed(machine, &transcript.text, &options.contains, &options.lacks)?;
    if transcript.code == options.exit {
        return Ok(transcript.text);
    }
    Err(Trouble {
        origin: Origin::Machine,
        happened: format!("it exited {}", transcript.code),
        expected: format!("the scenario expects exit {}", options.exit),
        seen: Some(transcript.text),
        next: None,
    })
}

/// What every run asks its machine before it applies anything: the
/// terminal's width once, then the machine's facts once per pass.
/// `src/out.rs` and `src/facts.rs` make those calls. `uname` is here
/// because it is the name `scutil` falls back to.
///
/// A run frozen on one of these was cut on its way in, before a
/// single declaration had asked the machine for anything.
const PREAMBLE: [&str; 5] = ["tput", "scutil", "uname", "id", "sw_vers"];

/// A killed run, held to the wound the scenario declared.
///
/// `spawn::wounded` proves that a call stood frozen. This proves which
/// one, on both counts a wound placed by number rests on.
///
/// The ledger is one. A shim writes its line only once a call is past
/// the wound, so a step killed after n calls leaves exactly n lines of
/// niwa's own. More than n means two calls raced for the number, which
/// is what `pool.rs` marks `racy` to keep out of a wounded case.
///
/// The frozen call is the other. It is the call one of the config's
/// declarations was making, so its tool is never one every run makes
/// on the way in. A niwa that asked its machine one more question
/// there would move every wound at once, and every scenario and
/// generated case that names one would go on passing on a run cut
/// somewhere it never meant.
fn wounded_where_it_says(
    held: &str,
    control: &Path,
    at: usize,
    allowed: u32,
) -> Result<(), Trouble> {
    let ledger = crate::calls::read(held)?;
    let made = ledger
        .iter()
        .filter(|call| usize::try_from(call.step).is_ok_and(|step| step == at))
        .count();
    let wound = format!("the step is killed after {allowed} of niwa's own calls");
    if made != usize::try_from(allowed).unwrap_or(usize::MAX) {
        return Err(Trouble {
            origin: Origin::Niwa,
            happened: format!("the run made {made} of them before it was killed"),
            expected: wound,
            seen: None,
            next: Some("take the racy declaration out of the case, or move the wound".to_string()),
        });
    }
    let frozen = std::fs::read_to_string(control.join(crate::inventory::WOUND_READY))
        .map_err(|error| {
            Trouble::plain(
                format!("the frozen call named no tool: {error}"),
                "a wound reports the call it froze".to_string(),
            )
        })?
        .trim()
        .to_string();
    // An empty read is not a tool named. It is the file caught before
    // its one write landed, and passing it would call a wound sound
    // without ever reading where it fell.
    if frozen.is_empty() {
        return Err(Trouble::plain(
            "the frozen call named no tool: the wound report was empty".to_string(),
            "a wound reports the call it froze".to_string(),
        ));
    }
    if !PREAMBLE.contains(&frozen.as_str()) {
        return Ok(());
    }
    Err(Trouble {
        origin: Origin::Niwa,
        happened: format!(
            "the run was frozen on `{frozen}`, which every run asks for before it applies anything"
        ),
        expected: format!("{wound}, and the call after them is one a declaration makes"),
        seen: None,
        next: Some("move the wound past the calls niwa makes on the way in".to_string()),
    })
}

/// A needle with the machine's own words written into it.
///
/// niwa expands `~` before it writes a path anywhere a person reads or
/// launchd runs, and the home is a fresh temporary directory no
/// scenario can spell. So a scenario writes `~/` and the machine's
/// home is what it is held against.
///
/// `[version]` is the version this repository publishes. The release
/// workflow reads it from the package with `cargo metadata`, names the
/// artifacts after it, and refuses to publish unless install.sh and
/// the site carry the same number, so the binary under test reporting
/// it is the publication claim itself. A scenario that installs the
/// artifact a person downloads holds what came down against it.
fn needle(machine: &Machine, text: &str) -> String {
    homed(machine, text, machine.home())
}

/// This needle with `~/` expanded to a home spelled the given way, and
/// `[version]` to the release under test.
fn homed(machine: &Machine, text: &str, home: &Path) -> String {
    let held = text.replace("~/", &format!("{}/", home.display()));
    match machine.release() {
        Some(release) => held.replace(VERSION, &release.version),
        None => held,
    }
}

/// Does this text hold what the scenario spelled?
///
/// niwa writes a path under the home the way `~` expanded, and on macOS
/// a temporary home stands under the `/var` that resolves to
/// `/private/var`. Which spelling niwa wrote is niwa's, so the text is
/// searched for both: the raw home and, where it differs, the
/// canonicalized one `scrubbed` reads back.
fn holds_needle(machine: &Machine, text: &str, spelled: &str) -> bool {
    let raw = needle(machine, spelled);
    if text.contains(raw.as_str()) {
        return true;
    }
    match machine.home().canonicalize() {
        Ok(canonical) if canonical != machine.home() => {
            text.contains(homed(machine, spelled, &canonical).as_str())
        }
        _ => false,
    }
}

/// What a scenario writes when it means the version this repository
/// publishes.
const VERSION: &str = "[version]";

/// What the run's screen must show, and what it must not.
///
/// A snapshot holds a whole screen and is the right tool for one a
/// person reads. These are for a screen no snapshot can hold: two
/// hundred progress lines, each carrying a clock.
fn showed(
    machine: &Machine,
    text: &str,
    contains: &[String],
    lacks: &[String],
) -> Result<(), Trouble> {
    for (needles, wanted) in [(contains, true), (lacks, false)] {
        for spelled in needles {
            let needle = &needle(machine, spelled);
            if holds_needle(machine, text, spelled) == wanted {
                continue;
            }
            let (happened, expected) = if wanted {
                (
                    format!("the screen never showed \"{needle}\""),
                    "the scenario expects the run to print it",
                )
            } else {
                (
                    format!("the screen showed \"{needle}\""),
                    "the scenario expects the run to print nothing of the kind",
                )
            };
            return Err(Trouble {
                origin: Origin::Niwa,
                happened,
                expected: expected.to_string(),
                seen: Some(text.to_string()),
                next: None,
            });
        }
    }
    Ok(())
}

/// Hold the transcript against the snapshot of the same name.
///
/// insta reports a mismatch by panicking, once it has printed the
/// difference and written the new snapshot beside the old one.
/// Catching that unwind keeps the machine: an unwind through the
/// runner would take the sandbox down with it, and a snapshot mismatch
/// is a red like any other, to be read on the machine it failed on.
fn compare(id: &str, name: &str, machine: &Machine, text: &str) -> Result<(), Trouble> {
    let text = scrubbed(machine, text);
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path("../../snapshots");
    settings.set_prepend_module_to_snapshot(false);
    // The summary line carries the seconds the run took. That is
    // true, and it is not the screen's contract.
    settings.add_filter(r"\d+\.\d+s", "[t]");
    let held = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        settings.bind(|| insta::assert_snapshot!(format!("{id}__{name}"), text));
    }));
    if held.is_ok() {
        return Ok(());
    }
    Err(Trouble {
        origin: Origin::Niwa,
        happened: format!("the terminal did not show what snapshot {name} holds"),
        expected: "the difference is printed above, and the new snapshot sits beside the old one"
            .to_string(),
        seen: None,
        next: Some(
            "run cargo insta review to accept a snapshot you changed on purpose".to_string(),
        ),
    })
}

/// A transcript with this machine's own paths taken out. The machine
/// is a fresh temporary directory every run, and macOS reaches it
/// through both `/var` and `/private/var`, so a path can arrive
/// spelled either way.
fn scrubbed(machine: &Machine, text: &str) -> String {
    let mut text = text.to_string();
    for (place, name) in [(machine.home(), "[home]"), (machine.root(), "[machine]")] {
        if let Ok(resolved) = place.canonicalize() {
            text = text.replace(&resolved.display().to_string(), name);
        }
        text = text.replace(&place.display().to_string(), name);
    }
    text
}

fn assert_file(machine: &Machine, path: &str, present: bool) -> Result<(), Trouble> {
    let resolved = resolve(machine.home(), path)?;
    // A link counts as present even when it dangles: the assertion is
    // about what niwa laid down, not about what it points at.
    let there = machine.stat(&resolved).is_ok();
    if present == there {
        return Ok(());
    }
    Err(Trouble::judged(
        if there {
            format!("{path} is there")
        } else {
            format!("{path} is not there")
        },
        format!(
            "the scenario expects it to be {}",
            if present { "there" } else { "gone" }
        ),
    ))
}

/// A path that has to be a directory.
///
/// The link is not followed, for the reason `assert_file` does not
/// follow one: what niwa laid down is the question, and a link
/// standing where a directory was asked for is a different answer.
fn assert_dir(machine: &Machine, path: &str) -> Result<(), Trouble> {
    let resolved = resolve(machine.home(), path)?;
    if machine.stat(&resolved).is_ok_and(|held| held.dir) {
        return Ok(());
    }
    Err(Trouble::judged(
        format!("{path} is no directory"),
        "the scenario expects a directory there".to_string(),
    ))
}

/// Text a file holds, or does not.
///
/// A file that cannot be read answers neither way, and says which of
/// the two it failed at. Bytes that are not UTF-8 are read lossily:
/// the needle is text, and text is what it is held against.
fn assert_text(machine: &Machine, path: &str, spelled: &str, held: bool) -> Result<(), Trouble> {
    let resolved = resolve(machine.home(), path)?;
    let needle = &needle(machine, spelled);
    let text = machine
        .text(&resolved)
        .map_err(|error| {
            Trouble::plain(
                format!("{path} could not be read: {error}"),
                "the scenario asks what that file holds".to_string(),
            )
        })?
        .ok_or_else(|| {
            Trouble::plain(
                format!("{path} is not there"),
                "the scenario asks what that file holds".to_string(),
            )
        })?;
    if holds_needle(machine, &text, spelled) == held {
        return Ok(());
    }
    Err(Trouble {
        origin: Origin::Niwa,
        happened: if held {
            format!("{path} does not hold it")
        } else {
            format!("{path} holds it")
        },
        expected: format!(
            "the scenario expects {path} to {} \"{needle}\"",
            if held { "hold" } else { "lack" }
        ),
        seen: Some(text),
        next: None,
    })
}

/// The permission bits a path wears, as `ls` and `stat` spell them.
///
/// A rendered secret is the reason this exists: the mode is part of
/// what the declaration asked for, and a file holding a token with the
/// wrong bits on it is a leak whatever the bytes say.
fn assert_mode(machine: &Machine, path: &str, wanted: &str) -> Result<(), Trouble> {
    let resolved = resolve(machine.home(), path)?;
    let held = machine.stat(&resolved).map_err(|error| {
        Trouble::plain(
            format!("{path} could not be read: {error}"),
            "the scenario asks what bits that path wears".to_string(),
        )
    })?;
    let worn = format!("{:o}", held.mode);
    if worn == wanted {
        return Ok(());
    }
    Err(Trouble::judged(
        format!("{path} wears {worn}"),
        format!("the scenario expects {wanted}"),
    ))
}

/// Text somewhere under a directory, or nowhere under it.
///
/// An archive names its files by the digest of what is in them, so no
/// scenario can spell the path. What it can say is that the plaintext
/// is nowhere in the tree, which is the claim a sealed archive makes.
fn assert_tree(machine: &Machine, path: &str, spelled: &str, held: bool) -> Result<(), Trouble> {
    let resolved = resolve(machine.home(), path)?;
    let needle = needle(machine, spelled);
    let found = machine.holder(&resolved, &needle).map_err(|happened| {
        Trouble::plain(
            happened,
            "the scenario asks what that tree holds".to_string(),
        )
    })?;
    match (held, found) {
        (true, Some(_)) | (false, None) => Ok(()),
        (true, None) => Err(Trouble::judged(
            format!("nothing under {path} holds it"),
            format!("the scenario expects some file under {path} to hold \"{needle}\""),
        )),
        (false, Some(found)) => Err(Trouble::judged(
            format!("{found} holds it"),
            format!("the scenario expects nothing under {path} to hold \"{needle}\""),
        )),
    }
}

/// Only paths inside the scenario's home are assertable. An absolute
/// path would name the developer's machine, which no drill may touch.
fn resolve(home: &Path, path: &str) -> Result<PathBuf, Trouble> {
    path.strip_prefix("~/").map_or_else(
        || {
            Err(Trouble::judged(
                format!("{path} names no place inside the machine"),
                "a path in an assertion starts with ~/".to_string(),
            ))
        },
        |rest| Ok(home.join(rest)),
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;
    use crate::inventory::Behavior;

    fn wound(behavior: Behavior, entry: &str, step: u32) -> Behaving {
        Behaving {
            tool: "brew".to_string(),
            entries: vec![entry.to_string()],
            behavior,
            step,
        }
    }

    fn took(entry: &str, behavior: &str, step: u32) -> String {
        format!(
            "{{\"tool\":\"brew\",\"argv\":[\"install\",\"hello\"],\
             \"entry\":\"{entry}\",\"behavior\":\"{behavior}\",\
             \"step\":{step},\"ms\":0,\"truncated\":false}}\n"
        )
    }

    /// A machine a killed step left behind: the tool it froze on, and
    /// the ledger it left, holding these calls at step 3, each one
    /// niwa's own.
    fn killed(machine: &Path, made: &[&str], frozen: &str) -> String {
        use std::fmt::Write as _;
        let mut lines = String::new();
        for tool in made {
            let _ = writeln!(
                lines,
                "{{\"tool\":\"{tool}\",\"argv\":[],\"entry\":\"an-entry\",\
                 \"step\":3,\"ms\":0,\"truncated\":false}}"
            );
        }
        std::fs::write(machine.join(crate::inventory::WOUND_READY), frozen).unwrap();
        lines
    }

    /// The ledger holds what the wound allowed, and the call it froze
    /// is one a declaration was making.
    #[test]
    fn a_wound_the_machine_agrees_with_is_no_trouble() {
        let machine = tempfile::tempdir().unwrap();
        let ledger = killed(machine.path(), &["tput", "scutil", "id", "sw_vers"], "brew");
        assert!(wounded_where_it_says(&ledger, machine.path(), 3, 4).is_ok());
    }

    /// Two calls racing for one number leave the ledger holding more
    /// than the wound allowed, which is what `racy` keeps out of a
    /// wounded case.
    #[test]
    fn a_ledger_that_holds_another_number_is_refused() {
        let machine = tempfile::tempdir().unwrap();
        let ledger = killed(
            machine.path(),
            &["tput", "scutil", "id", "sw_vers", "curl"],
            "curl",
        );
        let trouble = wounded_where_it_says(&ledger, machine.path(), 3, 4).unwrap_err();
        assert_eq!(
            trouble.happened,
            "the run made 5 of them before it was killed"
        );
        assert_eq!(
            trouble.expected,
            "the step is killed after 4 of niwa's own calls"
        );
    }

    /// A niwa that asked its machine one more question on the way in
    /// would freeze every wound placed by number one call short of the
    /// work, and this is what says so.
    #[test]
    fn a_wound_that_never_left_the_preamble_is_refused() {
        let machine = tempfile::tempdir().unwrap();
        let ledger = killed(machine.path(), &["tput", "scutil", "id"], "sw_vers");
        let trouble = wounded_where_it_says(&ledger, machine.path(), 3, 3).unwrap_err();
        assert!(
            trouble.happened.contains("`sw_vers`"),
            "{}",
            trouble.happened
        );
    }

    /// The ledger a killed step is read against is that step's own. A
    /// call from an earlier one answers for nothing here.
    #[test]
    fn a_call_from_an_earlier_step_is_not_counted() {
        let machine = tempfile::tempdir().unwrap();
        let ledger = killed(machine.path(), &["tput", "brew"], "brew");
        let trouble = wounded_where_it_says(&ledger, machine.path(), 4, 2).unwrap_err();
        assert_eq!(
            trouble.happened,
            "the run made 0 of them before it was killed"
        );
    }

    /// A plist launchd runs carries the home spelled out, because
    /// launchd expands nothing. The needle is spelled the way the
    /// declaration was and expanded the way niwa expanded it.
    ///
    /// The version is the other word a machine writes in: a scenario
    /// about the published artifact cannot spell a number that moves
    /// with every release.
    #[test]
    fn a_needle_carries_the_machines_own_words() {
        let (_ground, machine) = built();
        let home = machine.home().display().to_string();
        assert_eq!(
            needle(&machine, "~/.local/bin/sync-notes"),
            format!("{home}/.local/bin/sync-notes")
        );
        // The text is searched for the home as niwa may write it: the
        // raw spelling, and the canonicalized one macOS resolves `/var`
        // to under `/private/var`.
        let canonical = machine.home().canonicalize().unwrap();
        assert!(holds_needle(
            &machine,
            &format!("{}/.local/bin/x", canonical.display()),
            "~/.local/bin/x"
        ));
        assert!(holds_needle(
            &machine,
            &format!("{home}/.local/bin/x"),
            "~/.local/bin/x"
        ));
        assert!(!holds_needle(&machine, "/elsewhere/x", "~/.local/bin/x"));
        assert_eq!(
            needle(&machine, "<integer>900</integer>"),
            "<integer>900</integer>"
        );
        // A stub machine fetches no release, so there is no version
        // to write in and the word stands as the scenario spelled it.
        assert_eq!(needle(&machine, VERSION), VERSION);
    }

    /// An installer argument is a word on a command line, so only a
    /// `~/` that starts it is the home.
    #[test]
    fn an_install_argument_takes_the_home_only_at_its_start() {
        let (_ground, machine) = built();
        let home = machine.home().display().to_string();
        assert_eq!(homed_arg(&machine, "~/seed"), format!("{home}/seed"));
        assert_eq!(homed_arg(&machine, "github:x/~/y"), "github:x/~/y");
        assert_eq!(homed_arg(&machine, "--config"), "--config");
    }

    /// A wound freezes one call and waits to be let go. Over ssh that
    /// rendezvous is a poll on a connection, so the real world
    /// refuses one before anything boots for it.
    #[test]
    fn a_wound_is_refused_before_a_guest_is_booted_for_it() {
        let repo = Path::new(crate::REPO);
        let contracts =
            Contracts::load(&repo.join("drills/contracts"), crate::REPO.into()).unwrap();
        let scenario =
            crate::scenario::load(&repo.join("drills/scenarios/killed-mid-apply.luau")).unwrap();
        assert!(unrunnable(&scenario, &contracts, World::Stub).is_none());
        let (doing, trouble) = unrunnable(&scenario, &contracts, World::Real).unwrap();
        assert!(doing.contains("wounds"), "{doing}");
        assert!(
            trouble.expected.contains("stub world's"),
            "{}",
            trouble.expected
        );
    }

    /// A machine where the real tool answers has nothing to refuse at
    /// the call, so the ledger it left is what says what was asked.
    /// A shape no contract holds is red there,
    /// and no second machine overturns it.
    #[test]
    fn a_ledger_holding_a_shape_no_contract_answers_for_is_refused() {
        let repo = Path::new(crate::REPO);
        let contracts =
            Contracts::load(&repo.join("drills/contracts"), crate::REPO.into()).unwrap();
        let (_ground, machine) = built();
        std::fs::write(
            machine.control().join("calls.log"),
            "{\"tool\":\"softwareupdate\",\"argv\":[\"--install\",\"--all\"],\
             \"entry\":null,\"behavior\":null,\"step\":1,\"ms\":0,\
             \"truncated\":false,\"hand\":false}\n",
        )
        .unwrap();
        let trouble = unheld(&machine, &contracts, "a-planted-ledger")
            .expect("a shape nothing holds is trouble");
        assert!(
            trouble
                .happened
                .contains("`softwareupdate --install --all`"),
            "{}",
            trouble.happened
        );
        assert_eq!(trouble.next, Some(crate::harvest::Unaccounted::next()));
        assert!(trouble.origin == Origin::Niwa);
    }

    /// Two machines on one ground, each with a config, and a ledger on
    /// alpha that a run filled. A step on beta reaches alpha's places
    /// or the remotes, between two steps of alpha's own. Only a step
    /// that changes alpha is refused.
    fn across(id: &str, reach: &str) -> (tempfile::TempDir, PathBuf) {
        let held = tempfile::tempdir().unwrap();
        let source = held.path().join(format!("{id}.luau"));
        std::fs::write(
            &source,
            format!(
                "return scenario {{\n\
                 \tname = \"{id}\",\n\
                 \tcites = {{ \"C01-01\" }},\n\
                 \tbase = \"lived-in\",\n\
                 \tonly = \"stub\",\n\
                 \tmachines = {{ \"alpha\", \"beta\" }},\n\
                 \tsteps = {{\n\
                 \t\ton \"alpha\" {{\n\
                 \t\t\tgiven.config [[local niwa = require(\"@niwa\")]],\n\
                 \t\t\tsh [[: >\"$HOME/.probe-file\"]],\n\
                 \t\t\trun \"niwa plan\",\n\
                 \t\t}},\n\
                 \t\ton \"beta\" {{\n\
                 \t\t\tgiven.config [[local niwa = require(\"@niwa\")]],\n\
                 \t\t\tsh [[{reach}]],\n\
                 \t\t}},\n\
                 \t\ton \"alpha\" {{ sh [[: >\"$HOME/.probe-file\"]] }},\n\
                 \t}},\n\
                 }}\n"
            ),
        )
        .unwrap();
        (held, source)
    }

    fn walked(source: &Path) -> Verdict {
        let repo = Path::new(crate::REPO);
        let contracts =
            Contracts::load(&repo.join("drills/contracts"), crate::probe::tests::shim()).unwrap();
        let scenario = crate::scenario::load(source).unwrap();
        stub(
            &scenario,
            source,
            &repo.join("target/debug/niwa"),
            &contracts,
        )
    }

    /// A hand step on beta can reach alpha's home through the ground
    /// both stand on. The laws would judge alpha's two steps adjacent
    /// across a change neither made, so the step fails, naming the
    /// machine that changed and what changed. The whole ground is kept,
    /// and the report names it with the machine the step ran on.
    #[test]
    fn a_step_that_changes_another_machine_fails_there() {
        let (_held, source) = across(
            "reaches-across",
            "rm \"$NIWA_DRILL_REMOTES/../alpha/home/.probe-file\"",
        );
        let Verdict::Red(red) = walked(&source) else {
            panic!("a step that changed another machine went green");
        };
        let kept = red
            .rendered
            .lines()
            .find_map(|line| line.trim().strip_prefix("the machine is kept at "))
            .and_then(|place| place.strip_suffix(" (beta)"))
            .map(PathBuf::from);
        if let Some(kept) = &kept {
            std::fs::remove_dir_all(kept).unwrap();
        }
        assert!(
            red.rendered.contains("step 5 · on beta · sh"),
            "{}",
            red.rendered
        );
        assert!(
            red.rendered
                .contains("alpha changed while step 5 ran on beta: - ~/.probe-file"),
            "{}",
            red.rendered
        );
        assert!(!red.may_retry);
        let kept = kept.unwrap();
        assert!(
            kept.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("drill-reaches-across-")),
            "{}",
            kept.display()
        );
    }

    /// alpha's ledger is no law's place, and a negative read of it
    /// holds only while nothing else writes it. A step on beta that
    /// appends to it, empties it or takes it away fails there, naming
    /// alpha and the ledger.
    #[test]
    fn a_step_that_changes_another_machines_ledger_fails_there() {
        let ledger = "\"$NIWA_DRILL_REMOTES/../alpha/drill/calls.log\"";
        for (id, reach, change) in [
            (
                "appends-across",
                format!("echo x >>{ledger}"),
                "~ [root]/drill/calls.log · content",
            ),
            (
                "empties-across",
                format!(": >{ledger}"),
                "~ [root]/drill/calls.log · content",
            ),
            (
                "deletes-across",
                format!("rm {ledger}"),
                "- [root]/drill/calls.log",
            ),
        ] {
            let (_held, source) = across(id, &reach);
            let Verdict::Red(red) = walked(&source) else {
                panic!("{id}: a step that changed another machine's ledger went green");
            };
            if let Some(kept) = red
                .rendered
                .lines()
                .find_map(|line| line.trim().strip_prefix("the machine is kept at "))
                .and_then(|place| place.rsplit_once(" ("))
            {
                std::fs::remove_dir_all(kept.0).unwrap();
            }
            assert!(
                red.rendered
                    .contains(&format!("alpha changed while step 5 ran on beta: {change}")),
                "{id}: {}",
                red.rendered
            );
        }
    }

    /// The remotes are the one place both machines reach, so a step on
    /// beta that writes there changes no machine.
    #[test]
    fn a_step_that_writes_the_remotes_changes_no_machine() {
        let (_held, source) = across("reaches-upstream", ": >\"$NIWA_DRILL_REMOTES/.probe-file\"");
        let verdict = walked(&source);
        if let Verdict::Red(red) = &verdict {
            panic!("{}", red.rendered);
        }
    }

    #[test]
    fn a_machine_with_no_refusals_has_no_trouble() {
        let (_ground, machine) = built();
        assert!(violated(&machine).is_none());
    }

    /// One stub machine, built the way a scenario's own is, and the
    /// ground it stands on.
    fn built() -> (Ground, Machine) {
        let repo = Path::new(crate::REPO);
        let shim = crate::probe::tests::shim();
        let contracts = Contracts::load(&repo.join("drills/contracts"), shim).unwrap();
        let ground = Ground::new("a-refusal").unwrap();
        let machine = Machine::new(
            &contracts,
            Vec::new(),
            &repo.join("target/debug/niwa"),
            &[],
            World::Stub,
            Standing::Own(ground.plot(None, 0)),
        )
        .unwrap();
        (ground, machine)
    }

    /// The load-time guard reads the sources the scenario file spells
    /// out, and a hand command can write a config none of them holds.
    /// A heredoc is how a scenario writes one, so it is how this is
    /// asked.
    #[test]
    fn a_config_a_hand_command_wrote_is_read_again() {
        let (_ground, machine) = built();
        // The config is written onto the machine's own home, because
        // that is where the guard reads it: on a guest the home is
        // `/Users/<user>`, and the guard reaches it through the machine
        // and not the runner's own disk.
        let heredoc = "mkdir -p \"$HOME/.config/niwa\"\n\
             cat >\"$HOME/.config/niwa/init.luau\" <<'LUAU'\n\
             local niwa = require(\"@niwa\")\n\
             niwa.resource(\"drill.hand\", {\n\
             \tcheck = function(read) return read.exec(\"brew --prefix\").code == 0 end,\n\
             })\n\
             LUAU\n";
        let status = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(heredoc)
            .env("HOME", machine.home())
            .status()
            .unwrap();
        assert!(status.success());
        assert!(rescan(&machine, &["git"], &[]).is_none());
        let trouble = rescan(&machine, &["brew"], &[]).unwrap();
        assert_eq!(
            trouble.happened, "the command `brew --prefix` names brew",
            "{}",
            trouble.happened
        );
    }

    /// niwa reads a module beside `init.luau` as well, so a module a
    /// hand command wrote is read again too.
    #[test]
    fn a_module_a_hand_command_wrote_is_read_again() {
        let (_ground, machine) = built();
        let module = machine.home().join(".config/niwa/modules/dev.luau");
        std::fs::create_dir_all(module.parent().unwrap()).unwrap();
        std::fs::write(&module, "niwa.run(\"git init\", { creates = \"~/x\" })\n").unwrap();
        assert!(rescan(&machine, &["brew"], &[]).is_none());
        assert_eq!(
            rescan(&machine, &["git"], &[]).unwrap().happened,
            "the command `git init` names git"
        );
    }

    /// niwa follows a link under its config directory, and the guard
    /// reads nothing through one, so a link there is a refusal and not
    /// a file passed over.
    #[test]
    fn a_link_under_the_config_is_refused() {
        let (_ground, machine) = built();
        let config = machine.home().join(".config/niwa");
        std::fs::create_dir_all(&config).unwrap();
        let elsewhere = machine.root().join("tmp/elsewhere.luau");
        std::fs::write(
            &elsewhere,
            "niwa.run(\"git init\", { creates = \"~/x\" })\n",
        )
        .unwrap();
        std::os::unix::fs::symlink(&elsewhere, config.join("init.luau")).unwrap();
        let trouble = rescan(&machine, &["brew"], &[]).unwrap();
        assert!(
            trouble.happened.contains("is a link"),
            "{}",
            trouble.happened
        );
    }

    /// A machine whose config the scenario never wrote has nothing to
    /// read, and nothing to refuse.
    #[test]
    fn a_machine_with_no_config_yet_is_no_trouble() {
        let (_ground, machine) = built();
        assert!(rescan(&machine, &["brew"], &[]).is_none());
    }

    #[test]
    fn a_behavior_that_took_a_call_is_no_trouble() {
        assert!(
            unfired(
                &took("install-formulae", "hold_lock", 3),
                &[wound(Behavior::HoldLock, "install-formulae", 3)]
            )
            .is_none()
        );
    }

    /// Two wounds spelled with one word are still two wounds. The
    /// call that answered the first says nothing about the second.
    #[test]
    fn one_firing_does_not_answer_for_a_second_binding() {
        let trouble = unfired(
            &took("install-formulae", "hold_lock", 3),
            &[
                wound(Behavior::HoldLock, "install-formulae", 3),
                wound(Behavior::HoldLock, "install-casks", 5),
            ],
        )
        .unwrap();
        assert!(
            trouble
                .happened
                .contains("nothing reached brew hold_lock at step 5"),
            "{}",
            trouble.happened
        );
    }

    /// The same binding, the same step, and an entry the binding does
    /// not cover. Another entry's firing is not this one's.
    #[test]
    fn a_call_on_an_entry_the_binding_misses_does_not_count() {
        assert!(
            unfired(
                &took("install-casks", "hold_lock", 3),
                &[wound(Behavior::HoldLock, "install-formulae", 3)]
            )
            .is_some()
        );
    }

    #[test]
    fn a_behavior_nothing_reached_names_itself() {
        let trouble = unfired("", &[wound(Behavior::Hang, "install-formulae", 3)]).unwrap();
        assert!(
            trouble.happened.contains("nothing reached brew hang"),
            "{}",
            trouble.happened
        );
    }

    #[test]
    fn a_scenario_that_declared_no_world_is_held_to_nothing() {
        assert!(unfired("", &[]).is_none());
    }

    /// A ledger line the shim wrote that will not read back is a red
    /// gate, not a firing dropped in silence that could green a
    /// behavior nothing reached.
    #[test]
    fn a_ledger_line_that_is_not_a_call_is_a_trouble() {
        let trouble = unfired(
            "this is not a call\n",
            &[wound(Behavior::Hang, "install-formulae", 3)],
        )
        .unwrap();
        assert!(
            trouble.happened.contains("not a call"),
            "{}",
            trouble.happened
        );
    }

    #[test]
    fn a_refusal_names_the_invocation_and_the_way_out() {
        let (_ground, machine) = built();
        std::fs::write(
            machine.control().join("violations.log"),
            "{\"tool\":\"brew\",\"argv\":[\"install\",\"hello\"],\
             \"happened\":\"drills/contracts/brew.luau holds no entry for it\"}\n",
        )
        .unwrap();
        let trouble = violated(&machine).unwrap();
        assert!(
            trouble.happened.contains("`brew install hello`"),
            "{}",
            trouble.happened
        );
        assert!(
            trouble.happened.contains("holds no entry for it"),
            "{}",
            trouble.happened
        );
        assert_eq!(
            trouble.next.as_deref(),
            Some(
                format!(
                    "run {} harvest to propose the entry, then name and cite it",
                    crate::report::DRILLS
                )
                .as_str()
            )
        );
    }
}
