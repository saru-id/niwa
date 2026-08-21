//! Walk one scenario's steps against one throwaway machine.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::contract::Contracts;
use crate::inventory::{Behaving, Call, Violation};
use crate::laws::snapshot::{self, Mark};
use crate::laws::{Cited, Judgment, Law};
use crate::report::{Failure, Trouble};
use crate::sandbox::Sandbox;
use crate::scenario::{RunOptions, Scenario, Screen, Step};
use crate::spawn;

/// Run every step in order, on a machine of this scenario's own. A
/// scenario that fails keeps its machine, so the state that produced
/// the failure is still there to read.
///
/// What comes back is every law that judged the machine, each with
/// the rows that judgment read.
pub fn scenario(
    scenario: &Scenario,
    source: &Path,
    niwa: &Path,
    contracts: &Contracts,
) -> Result<Vec<Cited>, String> {
    let unbuilt = |happened: String| {
        Failure {
            id: scenario.id.clone(),
            doing: "building the machine".to_string(),
            trouble: Trouble::plain(
                happened,
                "every scenario runs on a temporary home of its own".to_string(),
            ),
            source: source.to_path_buf(),
            machine: None,
        }
        .render()
    };
    if let Some((doing, trouble)) = unrunnable(scenario, contracts) {
        return Err(Failure {
            id: scenario.id.clone(),
            doing,
            trouble,
            source: source.to_path_buf(),
            machine: None,
        }
        .render());
    }
    let behaviors = contracts.behaviors(&scenario.world).map_err(unbuilt)?;
    let declared = behaviors.clone();
    let sandbox =
        Sandbox::new(&scenario.id, contracts, behaviors, niwa, &scenario.knobs).map_err(unbuilt)?;
    // One mark per step, and one before the first. Every law is a
    // diff between two of them, and `marks[n]` is the machine as step
    // n left it.
    let mut marks = vec![snapshot::take(sandbox.root()).map_err(unbuilt)?];
    // What each step printed, for the laws that read a verb's own
    // screen. `screens[n]` belongs to step n + 1, and a step that
    // printed nothing holds nothing.
    let mut screens: Vec<Option<String>> = Vec::new();
    let inventoried: Vec<&str> = contracts.inventoried().collect();
    for (index, step) in scenario.steps.iter().enumerate() {
        let outcome = sandbox
            .at_step(index + 1, killed_after(step))
            .map_err(|happened| Trouble::plain(happened, "the shim reads the step".to_string()))
            .and_then(|()| perform(step, &sandbox, &scenario.id, &inventoried, index + 1));
        let taken = snapshot::take(sandbox.root());
        let (printed, refused) = match outcome {
            Ok(printed) => (printed, None),
            Err(trouble) => (None, Some(trouble)),
        };
        // A refusal comes first: a step that failed because a tool
        // answered nothing would otherwise report the exit code and
        // bury the reason for it.
        let trouble = violated(&sandbox.control()).or(refused).or_else(|| {
            taken.as_ref().err().map(|happened| {
                Trouble::plain(
                    happened.clone(),
                    "the machine can be read after every step".to_string(),
                )
            })
        });
        if let Some(trouble) = trouble {
            record(&sandbox, source, &marks, taken.as_ref().ok(), &[], None);
            return Err(Failure {
                id: scenario.id.clone(),
                doing: format!("step {} · {}", index + 1, spoken(step)),
                trouble,
                source: source.to_path_buf(),
                machine: Some(sandbox.keep()),
            }
            .render());
        }
        screens.push(printed);
        if let Ok(after) = taken {
            marks.push(after);
        }
    }
    // A world that wounded nothing is a scenario proving whatever it
    // would have proved anyway, and saying so on a green line.
    if let Some(trouble) = unfired(&sandbox.control(), &declared) {
        record(&sandbox, source, &marks, None, &[], None);
        return Err(Failure {
            id: scenario.id.clone(),
            doing: "the world this scenario declared".to_string(),
            trouble,
            source: source.to_path_buf(),
            machine: Some(sandbox.keep()),
        }
        .render());
    }
    lawful(scenario, source, sandbox, &marks, &screens)
}

/// What stops this scenario before its machine is built, and what the
/// runner was doing when it found out.
///
/// All three are read from the file alone. A scenario that cannot
/// prove what it says must not build a machine and run on it: the
/// green line would be the same either way.
fn unrunnable(scenario: &Scenario, contracts: &Contracts) -> Option<(String, Trouble)> {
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
    if let Some(trouble) = crate::exempt::unsound(&scenario.steps, contracts.inventoried()) {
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

/// The first query whose pattern names no tool the machines answer
/// for.
fn unmatchable(steps: &[Step], contracts: &Contracts) -> Option<String> {
    let tools: Vec<&str> = contracts.names().collect();
    steps.iter().find_map(|step| {
        let Step::Calls { pattern, check } = step else {
            return None;
        };
        crate::calls::unknown(pattern.as_deref(), check, &tools)
    })
}

/// The law pass: every scenario that got through its steps is held to
/// what every machine owes, and the green line names the laws that
/// judged it.
fn lawful(
    scenario: &Scenario,
    source: &Path,
    sandbox: Sandbox,
    marks: &[Mark],
    screens: &[Option<String>],
) -> Result<Vec<Cited>, String> {
    let broke = |trouble: Trouble, machine: PathBuf| {
        Failure {
            id: scenario.id.clone(),
            doing: "the laws, after the last step".to_string(),
            trouble,
            source: source.to_path_buf(),
            machine: Some(machine),
        }
        .render()
    };
    let judged = match crate::laws::judge(&sandbox, &scenario.steps, marks, screens) {
        Ok(judged) => judged,
        Err(trouble) => {
            record(&sandbox, source, marks, None, &[], None);
            return Err(broke(trouble, sandbox.keep()));
        }
    };
    let violated: Vec<String> = judged
        .laws
        .iter()
        .filter_map(|(law, judgment)| match &judgment.verdict {
            crate::laws::Verdict::Violated(what) => Some(format!("{} · {what}", law.id)),
            _ => None,
        })
        .collect();
    if violated.is_empty() {
        return Ok(judged
            .laws
            .iter()
            .filter(|(_, judgment)| matches!(judgment.verdict, crate::laws::Verdict::Judged))
            .map(|(law, judgment)| (*law, judgment.rows))
            .collect());
    }
    let read = format!("read {}", sandbox.control().join("laws").display());
    record(
        &sandbox,
        source,
        marks,
        None,
        &judged.injected,
        Some(&judged.laws),
    );
    Err(broke(
        Trouble {
            happened: violated.join("; "),
            expected: "every law holds on a machine every step passed on".to_string(),
            seen: None,
            next: Some(read),
        },
        sandbox.keep(),
    ))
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
    sandbox: &Sandbox,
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
    let _ = std::fs::copy(
        Path::new(crate::REPO).join(source),
        sandbox.control().join("scenario.luau"),
    );
    let laws = sandbox.control().join("laws");
    if std::fs::create_dir_all(&laws).is_err() {
        return;
    }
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
        let _ = std::fs::write(laws.join("diff.txt"), rendered);
    }
    if let Some(judged) = judged {
        let _ = std::fs::write(laws.join("verdict.txt"), crate::laws::verdicts(judged));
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
fn unfired(control: &Path, declared: &[Behaving]) -> Option<Trouble> {
    if declared.is_empty() {
        return None;
    }
    let held = std::fs::read_to_string(control.join("calls.log")).unwrap_or_default();
    let fired: Vec<Call> = held
        .lines()
        .filter_map(|line| serde_json::from_str::<Call>(line).ok())
        .filter(|call| call.behavior.is_some())
        .collect();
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
        happened: format!("nothing reached {}", missing.join(", ")),
        expected: "every behavior a world declares takes at least one call".to_string(),
        seen: None,
        next: Some(
            "move the behavior's step, or run the verb that reaches those entries".to_string(),
        ),
    })
}

/// Any invocation the machine's contracts did not hold.
///
/// The shim writes these and exits 121. It is niwa's grandchild, so
/// it cannot fail the scenario itself; reading the file after every
/// step is what pins a refusal to the step that caused it.
fn violated(control: &Path) -> Option<Trouble> {
    let held = std::fs::read_to_string(control.join("violations.log")).ok()?;
    let mut refused = held
        .lines()
        .filter_map(|line| serde_json::from_str::<Violation>(line).ok());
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
        happened: format!("niwa asked for `{asked}` · {}{also}", first.happened),
        expected: format!(
            "every invocation niwa makes of {} is named and cited in that file",
            first.tool
        ),
        seen: None,
        next: Some("run drills harvest to propose the entry, then name and cite it".to_string()),
    })
}

/// The step as the scenario file writes it, so a report and the file
/// read the same.
fn spoken(step: &Step) -> String {
    match step {
        Step::Config(_) => "given.config".to_string(),
        Step::Sh(command) => format!("sh \"{command}\""),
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
    sandbox: &Sandbox,
    id: &str,
    inventoried: &[&str],
    at: usize,
) -> Result<Option<String>, Trouble> {
    match step {
        Step::Config(source) => write_config(sandbox, source).map(|()| None),
        Step::Sh(command) => hand(sandbox, command, inventoried).map(|()| None),
        Step::Run { command, options } => run(sandbox, command, options, id, at).map(Some),
        Step::File { path, present } => assert_file(sandbox, path, *present).map(|()| None),
        Step::Dir { path } => assert_dir(sandbox, path).map(|()| None),
        Step::Text { path, needle, held } => {
            assert_text(sandbox, path, needle, *held).map(|()| None)
        }
        Step::Tree { path, needle, held } => {
            assert_tree(sandbox, path, needle, *held).map(|()| None)
        }
        Step::Mode { path, mode } => assert_mode(sandbox, path, mode).map(|()| None),
        Step::Calls { pattern, check } => {
            crate::calls::assert(&sandbox.control(), pattern.as_deref(), check).map(|()| None)
        }
    }
}

/// A hand command lays down a few files or takes one away. Ten
/// seconds is far past that and far inside a scenario's own budget.
const HAND: Duration = Duration::from_secs(10);

/// The scenario's own hand on the machine.
///
/// It runs on pipes and reads nothing: a command that waited for input
/// would hold the whole scenario until its deadline, and no step of a
/// scenario is there to be answered.
fn hand(sandbox: &Sandbox, command: &str, inventoried: &[&str]) -> Result<(), Trouble> {
    let transcript = spawn::piped(sandbox.shell(command), None, HAND)?;
    if transcript.code != 0 {
        return Err(Trouble {
            happened: format!("it exited {}", transcript.code),
            expected: "a command the scenario runs by hand succeeds".to_string(),
            seen: Some(transcript.text),
            next: None,
        });
    }
    rescan(sandbox.home(), inventoried).map_or(Ok(()), Err)
}

/// The guard again, over the config as the machine now holds it.
///
/// The load-time scan reads the `given.config` sources the file spells
/// out. A hand command can write that file too, so the guard runs once
/// more after every one of them. What has to hold is the config niwa
/// will read, not the one the scenario file shows. A machine with no
/// config yet has nothing to read.
fn rescan(home: &Path, inventoried: &[&str]) -> Option<Trouble> {
    let source = std::fs::read_to_string(home.join(".config/niwa/init.luau")).ok()?;
    crate::exempt::refused(&source, inventoried)
}

fn write_config(sandbox: &Sandbox, source: &str) -> Result<(), Trouble> {
    let expected = "the config lands at ~/.config/niwa/init.luau".to_string();
    let directory = sandbox.home().join(".config/niwa");
    std::fs::create_dir_all(&directory)
        .map_err(|error| Trouble::plain(error.to_string(), expected.clone()))?;
    std::fs::write(directory.join("init.luau"), source)
        .map_err(|error| Trouble::plain(error.to_string(), expected))
}

fn run(
    sandbox: &Sandbox,
    command: &[String],
    options: &RunOptions,
    id: &str,
    at: usize,
) -> Result<String, Trouble> {
    let mut spawned = sandbox.command();
    spawned.args(&command[1..]);
    // A killed run never ends on its own, so there is no exit code to
    // hold it to and no whole screen to hold against a snapshot. What
    // it leaves on the machine is the only thing it says.
    if let Some(allowed) = options.kill {
        let printed = spawn::wounded(spawned, options.deadline, &sandbox.control())?;
        wounded_where_it_says(&sandbox.control(), at, allowed)?;
        return Ok(printed);
    }
    let transcript = match &options.screen {
        Screen::Terminal(turns) => spawn::converse(spawned, turns, options.deadline)?,
        Screen::Piped => spawn::piped(spawned, options.stdin.as_deref(), options.deadline)?,
    };
    if let Some(name) = &options.snapshot {
        compare(id, name, sandbox, &transcript.text)?;
    }
    showed(
        sandbox.home(),
        &transcript.text,
        &options.contains,
        &options.lacks,
    )?;
    if transcript.code == options.exit {
        return Ok(transcript.text);
    }
    Err(Trouble {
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
fn wounded_where_it_says(control: &Path, at: usize, allowed: u32) -> Result<(), Trouble> {
    let ledger = crate::calls::read(control)?;
    let made = ledger
        .iter()
        .filter(|call| usize::try_from(call.step).is_ok_and(|step| step == at))
        .count();
    let wound = format!("the step is killed after {allowed} of niwa's own calls");
    if made != usize::try_from(allowed).unwrap_or(usize::MAX) {
        return Err(Trouble {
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
    if !PREAMBLE.contains(&frozen.as_str()) {
        return Ok(());
    }
    Err(Trouble {
        happened: format!(
            "the run was frozen on `{frozen}`, which every run asks for before it applies anything"
        ),
        expected: format!("{wound}, and the call after them is one a declaration makes"),
        seen: None,
        next: Some("move the wound past the calls niwa makes on the way in".to_string()),
    })
}

/// A needle with the machine's own home written into it.
///
/// niwa expands `~` before it writes a path anywhere a person reads or
/// launchd runs, and the home is a fresh temporary directory no
/// scenario can spell. So a scenario writes `~/` and the machine's
/// home is what it is held against.
fn needle(home: &Path, text: &str) -> String {
    text.replace("~/", &format!("{}/", home.display()))
}

/// What the run's screen must show, and what it must not.
///
/// A snapshot holds a whole screen and is the right tool for one a
/// person reads. These are for a screen no snapshot can hold: two
/// hundred progress lines, each carrying a clock.
fn showed(home: &Path, text: &str, contains: &[String], lacks: &[String]) -> Result<(), Trouble> {
    for (needles, wanted) in [(contains, true), (lacks, false)] {
        for spelled in needles {
            let needle = &needle(home, spelled);
            if text.contains(needle.as_str()) == wanted {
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
/// Catching that unwind keeps both, and keeps the machine: an unwind
/// through the runner would take the sandbox down with it.
fn compare(id: &str, name: &str, sandbox: &Sandbox, text: &str) -> Result<(), Trouble> {
    let text = scrubbed(sandbox, text);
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
        happened: format!("the terminal did not show what snapshot {name} holds"),
        expected: "the difference is printed above, and the new snapshot sits beside the old one"
            .to_string(),
        seen: None,
        next: Some(
            "run cargo insta review to accept a snapshot you changed on purpose".to_string(),
        ),
    })
}

/// A transcript with this machine's own paths taken out. The sandbox
/// is a fresh temporary directory every run, and macOS reaches it
/// through both `/var` and `/private/var`, so a path can arrive
/// spelled either way.
fn scrubbed(sandbox: &Sandbox, text: &str) -> String {
    let mut text = text.to_string();
    for (place, name) in [(sandbox.home(), "[home]"), (sandbox.root(), "[machine]")] {
        if let Ok(resolved) = place.canonicalize() {
            text = text.replace(&resolved.display().to_string(), name);
        }
        text = text.replace(&place.display().to_string(), name);
    }
    text
}

fn assert_file(sandbox: &Sandbox, path: &str, present: bool) -> Result<(), Trouble> {
    let resolved = resolve(sandbox.home(), path)?;
    // A link counts as present even when it dangles: the assertion is
    // about what niwa laid down, not about what it points at.
    let there = resolved.symlink_metadata().is_ok();
    if present == there {
        return Ok(());
    }
    Err(Trouble::plain(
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
fn assert_dir(sandbox: &Sandbox, path: &str) -> Result<(), Trouble> {
    let resolved = resolve(sandbox.home(), path)?;
    if resolved.symlink_metadata().is_ok_and(|held| held.is_dir()) {
        return Ok(());
    }
    Err(Trouble::plain(
        format!("{path} is no directory"),
        "the scenario expects a directory there".to_string(),
    ))
}

/// Text a file holds, or does not.
///
/// A file that cannot be read answers neither way, and says which of
/// the two it failed at. Bytes that are not UTF-8 are read lossily:
/// the needle is text, and text is what it is held against.
fn assert_text(sandbox: &Sandbox, path: &str, spelled: &str, held: bool) -> Result<(), Trouble> {
    let resolved = resolve(sandbox.home(), path)?;
    let needle = &needle(sandbox.home(), spelled);
    let text = std::fs::read(&resolved)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|error| {
            Trouble::plain(
                format!("{path} could not be read: {error}"),
                "the scenario asks what that file holds".to_string(),
            )
        })?;
    if text.contains(needle.as_str()) == held {
        return Ok(());
    }
    Err(Trouble {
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
fn assert_mode(sandbox: &Sandbox, path: &str, wanted: &str) -> Result<(), Trouble> {
    use std::os::unix::fs::PermissionsExt as _;
    let resolved = resolve(sandbox.home(), path)?;
    let held = std::fs::symlink_metadata(&resolved).map_err(|error| {
        Trouble::plain(
            format!("{path} could not be read: {error}"),
            "the scenario asks what bits that path wears".to_string(),
        )
    })?;
    let worn = format!("{:o}", held.permissions().mode() & 0o7777);
    if worn == wanted {
        return Ok(());
    }
    Err(Trouble::plain(
        format!("{path} wears {worn}"),
        format!("the scenario expects {wanted}"),
    ))
}

/// Text somewhere under a directory, or nowhere under it.
///
/// An archive names its files by the digest of what is in them, so no
/// scenario can spell the path. What it can say is that the plaintext
/// is nowhere in the tree, which is the claim a sealed archive makes.
fn assert_tree(sandbox: &Sandbox, path: &str, spelled: &str, held: bool) -> Result<(), Trouble> {
    let resolved = resolve(sandbox.home(), path)?;
    let needle = needle(sandbox.home(), spelled);
    let found = holder(&resolved, &needle).map_err(|happened| {
        Trouble::plain(
            happened,
            "the scenario asks what that tree holds".to_string(),
        )
    })?;
    match (held, found) {
        (true, Some(_)) | (false, None) => Ok(()),
        (true, None) => Err(Trouble::plain(
            format!("nothing under {path} holds it"),
            format!("the scenario expects some file under {path} to hold \"{needle}\""),
        )),
        (false, Some(found)) => Err(Trouble::plain(
            format!("{} holds it", found.display()),
            format!("the scenario expects nothing under {path} to hold \"{needle}\""),
        )),
    }
}

/// The first file under this directory holding the needle.
///
/// A directory that is not there holds nothing, which is the honest
/// answer for a machine that archived nothing yet. Bytes that are not
/// UTF-8 are read lossily: the needle is text.
fn holder(place: &Path, needle: &str) -> Result<Option<PathBuf>, String> {
    let listed = match std::fs::read_dir(place) {
        Ok(listed) => listed,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{} could not be read: {error}", place.display())),
    };
    for found in listed {
        let path = found
            .map_err(|error| format!("{} could not be read: {error}", place.display()))?
            .path();
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
        if meta.is_dir() {
            if let Some(held) = holder(&path, needle)? {
                return Ok(Some(held));
            }
        } else if meta.is_file() {
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
            if String::from_utf8_lossy(&bytes).contains(needle) {
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

/// Only paths inside the scenario's home are assertable. An absolute
/// path would name the developer's machine, which no drill may touch.
fn resolve(home: &Path, path: &str) -> Result<PathBuf, Trouble> {
    path.strip_prefix("~/").map_or_else(
        || {
            Err(Trouble::plain(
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

    /// A machine a killed step left behind: these calls in the ledger
    /// at step 3, each one niwa's own, and this tool frozen.
    fn killed(machine: &Path, made: &[&str], frozen: &str) {
        use std::fmt::Write as _;
        let mut lines = String::new();
        for tool in made {
            let _ = writeln!(
                lines,
                "{{\"tool\":\"{tool}\",\"argv\":[],\"entry\":\"an-entry\",\
                 \"step\":3,\"ms\":0,\"truncated\":false}}"
            );
        }
        std::fs::write(machine.join("calls.log"), lines).unwrap();
        std::fs::write(machine.join(crate::inventory::WOUND_READY), frozen).unwrap();
    }

    /// The ledger holds what the wound allowed, and the call it froze
    /// is one a declaration was making.
    #[test]
    fn a_wound_the_machine_agrees_with_is_no_trouble() {
        let machine = tempfile::tempdir().unwrap();
        killed(machine.path(), &["tput", "scutil", "id", "sw_vers"], "brew");
        assert!(wounded_where_it_says(machine.path(), 3, 4).is_ok());
    }

    /// Two calls racing for one number leave the ledger holding more
    /// than the wound allowed, which is what `racy` keeps out of a
    /// wounded case.
    #[test]
    fn a_ledger_that_holds_another_number_is_refused() {
        let machine = tempfile::tempdir().unwrap();
        killed(
            machine.path(),
            &["tput", "scutil", "id", "sw_vers", "curl"],
            "curl",
        );
        let trouble = wounded_where_it_says(machine.path(), 3, 4).unwrap_err();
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
        killed(machine.path(), &["tput", "scutil", "id"], "sw_vers");
        let trouble = wounded_where_it_says(machine.path(), 3, 3).unwrap_err();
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
        killed(machine.path(), &["tput", "brew"], "brew");
        let trouble = wounded_where_it_says(machine.path(), 4, 2).unwrap_err();
        assert_eq!(
            trouble.happened,
            "the run made 0 of them before it was killed"
        );
    }

    /// A plist launchd runs carries the home spelled out, because
    /// launchd expands nothing. The needle is spelled the way the
    /// declaration was and expanded the way niwa expanded it.
    #[test]
    fn a_needle_carries_the_machines_own_home() {
        let home = Path::new("/tmp/drill-x/home");
        assert_eq!(
            needle(home, "~/.local/bin/sync-notes"),
            "/tmp/drill-x/home/.local/bin/sync-notes"
        );
        assert_eq!(
            needle(home, "<integer>900</integer>"),
            "<integer>900</integer>"
        );
    }

    #[test]
    fn a_machine_with_no_refusals_has_no_trouble() {
        let machine = tempfile::tempdir().unwrap();
        assert!(violated(machine.path()).is_none());
    }

    /// The load-time guard reads the sources the scenario file spells
    /// out, and a hand command can write a config none of them holds.
    /// A heredoc is how a scenario writes one, so it is how this is
    /// asked.
    #[test]
    fn a_config_a_hand_command_wrote_is_read_again() {
        let home = tempfile::tempdir().unwrap();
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
            .env("HOME", home.path())
            .status()
            .unwrap();
        assert!(status.success());
        assert!(rescan(home.path(), &["git"]).is_none());
        let trouble = rescan(home.path(), &["brew"]).unwrap();
        assert_eq!(
            trouble.happened, "the command `brew --prefix` names brew",
            "{}",
            trouble.happened
        );
    }

    /// A machine whose config the scenario never wrote has nothing to
    /// read, and nothing to refuse.
    #[test]
    fn a_machine_with_no_config_yet_is_no_trouble() {
        let home = tempfile::tempdir().unwrap();
        assert!(rescan(home.path(), &["brew"]).is_none());
    }

    #[test]
    fn a_behavior_that_took_a_call_is_no_trouble() {
        let machine = tempfile::tempdir().unwrap();
        std::fs::write(
            machine.path().join("calls.log"),
            took("install-formulae", "hold_lock", 3),
        )
        .unwrap();
        assert!(
            unfired(
                machine.path(),
                &[wound(Behavior::HoldLock, "install-formulae", 3)]
            )
            .is_none()
        );
    }

    /// Two wounds spelled with one word are still two wounds. The
    /// call that answered the first says nothing about the second.
    #[test]
    fn one_firing_does_not_answer_for_a_second_binding() {
        let machine = tempfile::tempdir().unwrap();
        std::fs::write(
            machine.path().join("calls.log"),
            took("install-formulae", "hold_lock", 3),
        )
        .unwrap();
        let trouble = unfired(
            machine.path(),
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
        let machine = tempfile::tempdir().unwrap();
        std::fs::write(
            machine.path().join("calls.log"),
            took("install-casks", "hold_lock", 3),
        )
        .unwrap();
        assert!(
            unfired(
                machine.path(),
                &[wound(Behavior::HoldLock, "install-formulae", 3)]
            )
            .is_some()
        );
    }

    #[test]
    fn a_behavior_nothing_reached_names_itself() {
        let machine = tempfile::tempdir().unwrap();
        let trouble = unfired(
            machine.path(),
            &[wound(Behavior::Hang, "install-formulae", 3)],
        )
        .unwrap();
        assert!(
            trouble.happened.contains("nothing reached brew hang"),
            "{}",
            trouble.happened
        );
    }

    #[test]
    fn a_scenario_that_declared_no_world_is_held_to_nothing() {
        let machine = tempfile::tempdir().unwrap();
        assert!(unfired(machine.path(), &[]).is_none());
    }

    #[test]
    fn a_refusal_names_the_invocation_and_the_way_out() {
        let machine = tempfile::tempdir().unwrap();
        std::fs::write(
            machine.path().join("violations.log"),
            "{\"tool\":\"brew\",\"argv\":[\"install\",\"hello\"],\
             \"happened\":\"drills/contracts/brew.luau holds no entry for it\"}\n",
        )
        .unwrap();
        let trouble = violated(machine.path()).unwrap();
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
            Some("run drills harvest to propose the entry, then name and cite it")
        );
    }
}
