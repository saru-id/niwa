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

use std::path::Path;
use std::time::Duration;

use crate::pty;
use crate::report::Trouble;
use crate::sandbox::Sandbox;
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
/// Only the first half is judged here: the injected plan changes
/// nothing outside niwa's own state directory, which is where a plan
/// pass keeps its bookkeeping and lays no effect.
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

/// Every law, in the order the spec names them.
pub const ALL: [&Law; 3] = [&READING, &PREDICTION, &HEALTH];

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
    niwa: &Path,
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
    let plan = inject(sandbox, niwa, &["plan", "--json"])?;
    let doctor = inject(sandbox, niwa, &["doctor"])?;
    // One verdict per law, in the table's own order.
    let verdicts = [
        reading(&plan, last),
        prediction(last, &plan),
        health(&plan, &doctor),
    ];
    Ok(ALL.into_iter().zip(verdicts).collect())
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

/// L4, first half. The injected plan laid no effect: what it changed
/// outside niwa's own bookkeeping is nothing.
fn prediction(last: &Mark, plan: &Injected) -> Verdict {
    let moved = carve::kept(snapshot::diff(last, &plan.after));
    if moved.is_empty() {
        Verdict::Judged
    } else {
        Verdict::Violated(format!("the injected plan changed {}", spoken(&moved)))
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
fn inject(sandbox: &Sandbox, niwa: &Path, argv: &[&str]) -> Result<Injected, Trouble> {
    let mut command = sandbox.command(niwa);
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

    fn violation(verdict: &Verdict) -> String {
        match verdict {
            Verdict::Violated(what) => what.clone(),
            Verdict::Judged => panic!("the law judged the machine lawful"),
            Verdict::NotApplicable(why) => panic!("the law did not apply: {why}"),
        }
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
            violation(&prediction(&before, &plan)),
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
        assert!(matches!(prediction(&before, &plan), Verdict::Judged));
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
