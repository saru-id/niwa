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

use std::time::Duration;

use crate::pty;
use crate::report::Trouble;
use crate::sandbox::Sandbox;
use crate::scenario::Step;
use snapshot::Mark;

/// One law, and the rows that bound it.
pub struct Law {
    /// The name a green line and a verdict spell.
    pub id: &'static str,
    /// What the law says, in the words the report uses.
    pub title: &'static str,
    /// The claims matrix rows this law is judged against. A law is
    /// never stricter than what these rows say.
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
/// C01-03 lets a `changed`-gated `niwa.run` move the machine on a
/// second apply, and this law does not read that: the scenario
/// vocabulary has no way to declare a `run`, so no machine judged
/// here holds one. A scenario that could would need the carve-out
/// read from the call ledger.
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
/// history still browses them (C09-06), and the stamp stays (C10-06).
///
/// Only the restoring half of C09-05 is judged. What undo cannot take
/// back is a `run` or a `once`, and the scenario vocabulary declares
/// neither, so no machine here holds anything irreversible for undo
/// to name.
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
    Judged,
    /// The law's precondition is absent, named here.
    NotApplicable(String),
    /// What the machine did that the law forbids.
    Violated(String),
}

/// A law pass injects verbs, and a verb that will not finish must not
/// hold the scenario tier open. Twenty seconds is longer than any
/// healed verb takes on a stub machine and far inside the tier's own
/// budget.
const INJECTED: Duration = Duration::from_secs(20);

/// One injected verb: what it exited with, what it printed, and the
/// machine it left behind.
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
/// never a wounded one. The calls it makes land in the ledger at step
/// zero, where no scenario's own query can see them.
pub fn judge(
    sandbox: &Sandbox,
    steps: &[Step],
    marks: &[Mark],
) -> Result<Vec<(&'static Law, Verdict)>, Trouble> {
    let last = marks.last().ok_or_else(|| {
        Trouble::plain(
            "the machine was never read".to_string(),
            "a mark is taken before the first step".to_string(),
        )
    })?;
    sandbox
        .at_step(0)
        .map_err(|happened| Trouble::plain(happened, "the laws meet a healed world".to_string()))?;
    // A scenario that uninstalled niwa left no binary to ask. The
    // laws that read an injected verb say so, rather than reporting a
    // machine that could not answer.
    let injected = if sandbox.niwa().exists() {
        Some((
            inject(sandbox, &["plan", "--json"])?,
            inject(sandbox, &["doctor"])?,
        ))
    } else {
        None
    };
    let gone = || Verdict::NotApplicable("niwa is no longer on the machine".to_string());
    // One verdict per law, in the table's own order.
    let verdicts = [
        idempotent(steps, marks),
        restored(steps, marks),
        injected
            .as_ref()
            .map_or_else(gone, |(plan, _)| reading(plan, last)),
        prediction(steps, marks, last, injected.as_ref().map(|(plan, _)| plan)),
        injected
            .as_ref()
            .map_or_else(gone, |(plan, doctor)| health(plan, doctor)),
        uninstalled(steps, marks),
    ];
    Ok(ALL.into_iter().zip(verdicts).collect())
}

/// L1. The second of two applies standing adjacent changed nothing
/// outside the carve-outs.
fn idempotent(steps: &[Step], marks: &[Mark]) -> Verdict {
    let pairs = pairs(steps, applied, applied);
    if pairs.is_empty() {
        return Verdict::NotApplicable(
            "no two applies of one config stand adjacent in the steps".to_string(),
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
    if moved.is_empty() {
        Verdict::Judged
    } else {
        Verdict::Violated(moved.join("; "))
    }
}

/// L2. The machine after an undo is the machine before the apply the
/// undo reversed.
fn restored(steps: &[Step], marks: &[Mark]) -> Verdict {
    let pairs = pairs(steps, applied, undone);
    if pairs.is_empty() {
        return Verdict::NotApplicable("no undo follows an apply in the steps".to_string());
    }
    let mut left = Vec::new();
    for (apply, undo) in pairs {
        let (Some(before), Some(after)) = (marks.get(apply - 1), marks.get(undo)) else {
            continue;
        };
        let changes = carve::kept(snapshot::diff(before, after));
        if !changes.is_empty() {
            left.push(format!(
                "the undo at step {undo} left {} of the apply at step {apply}",
                spoken(&changes)
            ));
        }
    }
    if left.is_empty() {
        Verdict::Judged
    } else {
        Verdict::Violated(left.join("; "))
    }
}

/// The paths niwa's own installation owns. Uninstall takes these and
/// the binary; everything else in the home is the machine's.
const INSTALLED: [&str; 2] = ["~/.local/share/niwa", "~/Library/LaunchAgents/"];

/// Where the binary stands on a drill machine.
const BINARY: &str = "[bin]/niwa";

/// L6. Uninstall took niwa off the machine, kept what the rows say it
/// keeps, and left everything the scenario put there.
fn uninstalled(steps: &[Step], marks: &[Mark]) -> Verdict {
    let Some(step) = steps.iter().position(removed) else {
        return Verdict::NotApplicable("no uninstall stands in the steps".to_string());
    };
    let (Some(first), Some(before), Some(after)) =
        (marks.first(), marks.get(step), marks.get(step + 1))
    else {
        return Verdict::NotApplicable("the uninstall left no mark".to_string());
    };
    let mut broke = Vec::new();
    for gone in std::iter::once(BINARY).chain(INSTALLED) {
        if after
            .keys()
            .any(|path| path == gone || path.starts_with(gone))
        {
            broke.push(format!("{gone} is still there"));
        }
    }
    // The journal and its archives are the one thing uninstall keeps
    // without being asked, and `--purge` is the asking.
    let journal = "~/.local/state/niwa";
    let held = after.keys().any(|path| path.starts_with(journal));
    match (purged(steps, step), held) {
        (true, true) => broke.push("--purge left the journal behind".to_string()),
        (false, false) => broke.push("the journal went with it".to_string()),
        _ => {}
    }
    if !after.contains_key("~/.config/niwa/init.luau") {
        broke.push("the config repo went with it".to_string());
    }
    // C13-02 from the other side: what the scenario put on the
    // machine is not niwa's to take.
    for change in carve::kept(snapshot::diff(first, before)) {
        let snapshot::Change::Added(path) = &change else {
            continue;
        };
        if path.starts_with("~/")
            && !INSTALLED.iter().any(|held| path.starts_with(held))
            && !after.contains_key(path)
        {
            broke.push(format!("{path} went with it"));
        }
    }
    if broke.is_empty() {
        Verdict::Judged
    } else {
        Verdict::Violated(broke.join("; "))
    }
}

/// L3. Every file and link the plan speaks about is on the machine if
/// the plan says it is there, and is not if the plan says it would
/// make it. Those two kinds are the ones whose actual state is a path
/// this mark holds; a package's presence is its own tool's ledger,
/// and the contracts own that.
///
/// `unchecked` is no claim: the plan says outright it did not look.
fn reading(plan: &Injected, last: &Mark) -> Verdict {
    let Some(document) = document(&plan.text) else {
        // A config that will not load says nothing about whether the
        // three states agree, and it is the config's own report.
        return if plan.code == 1 {
            Verdict::NotApplicable("the injected plan could not read the config".to_string())
        } else {
            Verdict::Violated(format!(
                "the injected plan exited {} and printed no document",
                plan.code
            ))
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
    if disagreed.is_empty() {
        Verdict::Judged
    } else {
        Verdict::Violated(disagreed.join(", "))
    }
}

/// L4. The injected plan laid no effect, and every plan the scenario
/// ran told the apply that followed it what kind of run to expect.
fn prediction(steps: &[Step], marks: &[Mark], last: &Mark, plan: Option<&Injected>) -> Verdict {
    let mut broke = Vec::new();
    // Both halves are read, and a law nothing was read for is not a
    // law that held.
    let mut read = plan.is_some();
    if let Some(plan) = plan {
        let suppressed = carve::kept(snapshot::diff(last, &plan.after));
        if !suppressed.is_empty() {
            broke.push(format!("the injected plan changed {}", spoken(&suppressed)));
        }
    }
    for (first, second) in pairs(steps, planned, applied) {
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
        read = true;
        if pending && changes.is_empty() {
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
    if !broke.is_empty() {
        return Verdict::Violated(broke.join("; "));
    }
    if read {
        Verdict::Judged
    } else {
        Verdict::NotApplicable(
            "no plan was injected, and no plan stands before an apply in the steps".to_string(),
        )
    }
}

/// What one step changed, outside the carve-outs. `marks[n]` is the
/// machine as step n left it, so step n's own diff runs from `n - 1`.
fn between(marks: &[Mark], step: usize) -> Option<Vec<snapshot::Change>> {
    let before = marks.get(step - 1)?;
    let after = marks.get(step)?;
    Some(carve::kept(snapshot::diff(before, after)))
}

/// An apply the laws can measure: the whole config, and it finished.
///
/// `--interactive` and `--only` apply part of the config on purpose,
/// so what they leave undone is a decision and not a disagreement.
/// An apply the scenario expected to fail applied whatever it reached
/// before it stopped.
fn applied(step: &Step) -> bool {
    match step {
        Step::Run { command, options } => {
            command.get(1).is_some_and(|verb| verb == "apply")
                && options.exit == 0
                && !command
                    .iter()
                    .any(|word| word == "--interactive" || word == "--only")
        }
        Step::Config(_) | Step::File { .. } | Step::Calls { .. } => false,
    }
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
    match step {
        Step::File { .. } | Step::Calls { .. } => true,
        Step::Run { command, .. } => {
            matches!(command.get(1).map(String::as_str), Some("plan" | "check"))
        }
        Step::Config(_) => false,
    }
}

/// Every pair of steps of these two shapes standing adjacent, as step
/// numbers a report and a mark both count from one.
fn pairs(
    steps: &[Step],
    first: fn(&Step) -> bool,
    second: fn(&Step) -> bool,
) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        if !first(step) {
            continue;
        }
        let Some(next) = steps
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(_, held)| !inert(held))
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
    match steps.get(step - 1)? {
        Step::Run { options, .. } => Some(options.exit),
        Step::Config(_) | Step::File { .. } | Step::Calls { .. } => None,
    }
}

/// L5. The doctor the pass injects finds a healthy machine, and
/// finding it changes nothing.
fn health(plan: &Injected, doctor: &Injected) -> Verdict {
    if doctor.code != 0 {
        let failed: Vec<&str> = doctor
            .text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('✗'))
            .collect();
        return Verdict::Violated(format!(
            "niwa doctor exited {} · {}",
            doctor.code,
            failed.join(" · ")
        ));
    }
    let moved = carve::kept(snapshot::diff(&plan.after, &doctor.after));
    if moved.is_empty() {
        Verdict::Judged
    } else {
        Verdict::Violated(format!("niwa doctor changed {}", spoken(&moved)))
    }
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
fn inject(sandbox: &Sandbox, argv: &[&str]) -> Result<Injected, Trouble> {
    let mut command = sandbox.command();
    command.args(argv);
    let transcript = pty::converse(command, &[], INJECTED)?;
    let after = snapshot::take(sandbox.root()).map_err(|happened| {
        Trouble::plain(
            happened,
            "the machine can be read after every injected verb".to_string(),
        )
    })?;
    Ok(Injected {
        code: transcript.code,
        text: transcript.text,
        after,
    })
}

/// One line per law, left on the machine a failure keeps. Each line
/// names the rows the law is bound to, so a law that looks wrong is
/// read against the words it comes from.
pub fn verdicts(judged: &[(&'static Law, Verdict)]) -> String {
    use std::fmt::Write as _;
    let mut rendered = String::new();
    for (law, verdict) in judged {
        let rows = law.rows.join(", ");
        let _ = match verdict {
            Verdict::Judged => writeln!(rendered, "{} · judged · {rows} · {}", law.id, law.title),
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

    /// A machine holding the named paths under its home, and the mark
    /// of it.
    fn machine(paths: &[&str]) -> (tempfile::TempDir, Mark) {
        let root = tempfile::tempdir().unwrap();
        for path in paths {
            lay(root.path(), path);
        }
        let mark = snapshot::take(root.path()).unwrap();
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
            deadline: Duration::from_secs(1),
            snapshot: None,
            tty: Vec::new(),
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
        let mark = snapshot::take(root.path()).unwrap();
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

    fn violation(verdict: &Verdict) -> String {
        match verdict {
            Verdict::Violated(what) => what.clone(),
            Verdict::Judged => panic!("the law judged the machine lawful"),
            Verdict::NotApplicable(why) => panic!("the law did not apply: {why}"),
        }
    }

    /// The negative control: the second apply of a pair moved the
    /// machine, which is the one thing L1 is here to catch.
    #[test]
    fn a_second_apply_that_moved_the_machine_violates_l1() {
        let (root, first) = machine(&[".zshrc"]);
        let second = snapshot::take(root.path()).unwrap();
        lay(root.path(), ".hushlogin");
        let third = snapshot::take(root.path()).unwrap();
        assert_eq!(
            violation(&idempotent(&[apply(0), apply(0)], &[first, second, third])),
            "step 2 changed + ~/.hushlogin"
        );
    }

    /// "Almost nothing" is the journal and the archives beside it.
    #[test]
    fn a_second_apply_that_only_archived_is_judged() {
        let (root, first) = machine(&[".zshrc", ".local/state/niwa/journal.json"]);
        let second = snapshot::take(root.path()).unwrap();
        lay(root.path(), ".local/state/niwa/archive/1/zshrc");
        let third = snapshot::take(root.path()).unwrap();
        assert!(matches!(
            idempotent(&[apply(0), apply(0)], &[first, second, third]),
            Verdict::Judged
        ));
    }

    /// A file assertion and a plan leave the machine as they found
    /// it, so the applies on either side are still adjacent.
    #[test]
    fn a_plan_between_two_applies_leaves_them_adjacent() {
        let (root, first) = machine(&[".zshrc"]);
        let second = snapshot::take(root.path()).unwrap();
        let third = snapshot::take(root.path()).unwrap();
        let fourth = snapshot::take(root.path()).unwrap();
        lay(root.path(), ".hushlogin");
        let fifth = snapshot::take(root.path()).unwrap();
        let steps = [apply(0), assertion(), planning(0), apply(0)];
        let marks = [first, second, third, fourth, fifth];
        assert!(
            violation(&idempotent(&steps, &marks)).contains("step 4 changed"),
            "the pair was not found"
        );
    }

    /// A config between two applies is a different config, and the
    /// row is about applying the same one twice.
    #[test]
    fn a_config_between_two_applies_parts_them() {
        let (_root, mark) = machine(&[]);
        let steps = [apply(0), Step::Config(String::new()), apply(0)];
        assert!(matches!(
            idempotent(&steps, std::slice::from_ref(&mark)),
            Verdict::NotApplicable(_)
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
        assert!(matches!(
            idempotent(&steps, std::slice::from_ref(&mark)),
            Verdict::NotApplicable(_)
        ));
    }

    /// An apply the scenario expected to fail applied only what it
    /// reached, so the apply after it has work left to do.
    #[test]
    fn an_apply_that_failed_is_no_pair() {
        let (_root, mark) = machine(&[]);
        assert!(matches!(
            idempotent(&[apply(1), apply(0)], std::slice::from_ref(&mark)),
            Verdict::NotApplicable(_)
        ));
    }

    /// The negative control: the undo gave back one of the two files
    /// the apply wrote and kept the other.
    #[test]
    fn an_undo_that_left_the_applys_file_violates_l2() {
        let (root, first) = machine(&[]);
        lay(root.path(), ".written-by-the-apply");
        let second = snapshot::take(root.path()).unwrap();
        let third = snapshot::take(root.path()).unwrap();
        assert_eq!(
            violation(&restored(&[apply(0), undo()], &[first, second, third])),
            "the undo at step 2 left + ~/.written-by-the-apply of the apply at step 1"
        );
    }

    #[test]
    fn an_undo_that_put_the_machine_back_is_judged() {
        let (root, first) = machine(&[]);
        lay(root.path(), ".written-by-the-apply");
        let second = snapshot::take(root.path()).unwrap();
        std::fs::remove_file(root.path().join("home/.written-by-the-apply")).unwrap();
        let third = snapshot::take(root.path()).unwrap();
        assert!(matches!(
            restored(&[apply(0), undo()], &[first, second, third]),
            Verdict::Judged
        ));
    }

    #[test]
    fn an_undo_with_no_apply_before_it_does_not_apply() {
        let (_root, mark) = machine(&[]);
        assert!(matches!(
            restored(&[undo()], std::slice::from_ref(&mark)),
            Verdict::NotApplicable(_)
        ));
    }

    /// The negative control: uninstall is the one verb that takes the
    /// binary, and a binary still standing is the law's whole point.
    #[test]
    fn an_uninstall_that_left_the_binary_violates_l6() {
        let (root, first) = lived_in();
        let before = snapshot::take(root.path()).unwrap();
        let after = snapshot::take(root.path()).unwrap();
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), uninstall()],
                &[first, before, after]
            )),
            "[bin]/niwa is still there"
        );
    }

    #[test]
    fn an_uninstall_that_took_the_journal_violates_l6() {
        let (root, first) = lived_in();
        let before = snapshot::take(root.path()).unwrap();
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        std::fs::remove_dir_all(root.path().join("home/.local/state/niwa")).unwrap();
        let after = snapshot::take(root.path()).unwrap();
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), uninstall()],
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
        let before = snapshot::take(root.path()).unwrap();
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        std::fs::remove_file(root.path().join("home/.made-by-the-apply")).unwrap();
        let after = snapshot::take(root.path()).unwrap();
        assert_eq!(
            violation(&uninstalled(
                &[apply(0), uninstall()],
                &[first, before, after]
            )),
            "~/.made-by-the-apply went with it"
        );
    }

    #[test]
    fn an_uninstall_that_took_only_niwa_is_judged() {
        let (root, first) = lived_in();
        lay(root.path(), ".local/share/niwa/types.luau");
        let before = snapshot::take(root.path()).unwrap();
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        std::fs::remove_dir_all(root.path().join("home/.local/share/niwa")).unwrap();
        let after = snapshot::take(root.path()).unwrap();
        assert!(matches!(
            uninstalled(&[apply(0), uninstall()], &[first, before, after]),
            Verdict::Judged
        ));
    }

    /// `--purge` is the one way to ask for the journal too, and a
    /// purge that kept it did not do what it was asked.
    #[test]
    fn a_purge_that_kept_the_journal_violates_l6() {
        let (root, first) = lived_in();
        let before = snapshot::take(root.path()).unwrap();
        std::fs::remove_file(root.path().join("bin/niwa")).unwrap();
        let after = snapshot::take(root.path()).unwrap();
        let purge = run(&["niwa", "uninstall", "--purge"], 0);
        assert_eq!(
            violation(&uninstalled(&[apply(0), purge], &[first, before, after])),
            "--purge left the journal behind"
        );
    }

    #[test]
    fn a_scenario_with_no_uninstall_does_not_apply() {
        let (_root, mark) = machine(&[]);
        assert!(matches!(
            uninstalled(&[apply(0)], std::slice::from_ref(&mark)),
            Verdict::NotApplicable(_)
        ));
    }

    #[test]
    fn a_pending_plan_whose_apply_changed_nothing_violates_l4() {
        let (root, first) = machine(&[".zshrc"]);
        let second = snapshot::take(root.path()).unwrap();
        let third = snapshot::take(root.path()).unwrap();
        let last = snapshot::take(root.path()).unwrap();
        let plan = injected(2, "", snapshot::take(root.path()).unwrap());
        assert_eq!(
            violation(&prediction(
                &[planning(2), apply(0)],
                &[first, second, third],
                &last,
                Some(&plan)
            )),
            "the plan at step 1 found work pending, and the apply at step 2 changed nothing"
        );
    }

    #[test]
    fn an_in_sync_plan_whose_apply_moved_the_machine_violates_l4() {
        let (root, first) = machine(&[".zshrc"]);
        let second = snapshot::take(root.path()).unwrap();
        lay(root.path(), ".hushlogin");
        let third = snapshot::take(root.path()).unwrap();
        let last = snapshot::take(root.path()).unwrap();
        let plan = injected(0, "", snapshot::take(root.path()).unwrap());
        assert_eq!(
            violation(&prediction(
                &[planning(0), apply(0)],
                &[first, second, third],
                &last,
                Some(&plan)
            )),
            "the plan at step 1 found nothing pending, and the apply at step 2 changed + ~/.hushlogin"
        );
    }

    #[test]
    fn a_pending_plan_whose_apply_moved_the_machine_is_judged() {
        let (root, first) = machine(&[".zshrc"]);
        let second = snapshot::take(root.path()).unwrap();
        lay(root.path(), ".hushlogin");
        let third = snapshot::take(root.path()).unwrap();
        let last = snapshot::take(root.path()).unwrap();
        let plan = injected(2, "", snapshot::take(root.path()).unwrap());
        assert!(matches!(
            prediction(
                &[planning(2), apply(0)],
                &[first, second, third],
                &last,
                Some(&plan)
            ),
            Verdict::Judged
        ));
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
        assert!(matches!(reading(&plan, &mark), Verdict::Judged));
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
        assert!(matches!(reading(&plan, &mark), Verdict::Judged));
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
        assert!(matches!(reading(&plan, &mark), Verdict::NotApplicable(_)));
    }

    #[test]
    fn a_plan_that_laid_an_effect_violates_l4() {
        let (root, before) = machine(&[".zshrc"]);
        lay(root.path(), ".hushlogin");
        let plan = injected(2, "", snapshot::take(root.path()).unwrap());
        assert_eq!(
            violation(&prediction(&[], &[], &before, Some(&plan))),
            "the injected plan changed + ~/.hushlogin"
        );
    }

    /// niwa's own state directory is bookkeeping, and a law that read
    /// it as an effect would be stricter than C07-01.
    #[test]
    fn a_plan_that_only_moved_niwas_bookkeeping_is_judged() {
        let (root, before) = machine(&[".zshrc", ".local/state/niwa/journal.json"]);
        lay(root.path(), ".local/state/niwa/digest.json");
        let plan = injected(2, "", snapshot::take(root.path()).unwrap());
        assert!(matches!(
            prediction(&[], &[], &before, Some(&plan)),
            Verdict::Judged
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
        let doctor = injected(0, "", snapshot::take(root.path()).unwrap());
        assert_eq!(
            violation(&health(&plan, &doctor)),
            "niwa doctor changed + ~/.hushlogin"
        );
    }

    #[test]
    fn a_verdict_line_names_the_rows_the_law_comes_from() {
        let rendered = verdicts(&[(&READING, Verdict::Violated("nothing agrees".to_string()))]);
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
                let shape: Vec<char> = row.chars().collect();
                assert!(
                    shape.len() == 6
                        && shape[0] == 'C'
                        && shape[3] == '-'
                        && shape[1..3].iter().all(char::is_ascii_digit)
                        && shape[4..6].iter().all(char::is_ascii_digit),
                    "{} cites {row}, which is not shaped like C07-02",
                    law.id
                );
            }
        }
    }
}
