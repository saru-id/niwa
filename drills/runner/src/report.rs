//! What a failed scenario says.
//!
//! Every report answers the same four questions in order: what was
//! being done, what happened, what to do next, and what state the
//! machine is in. What to do next is always a command that runs the
//! same scenario again, so nobody has to rebuild it from the report.

use std::path::{Path, PathBuf};

/// Where a trouble came from.
///
/// It is what decides whether a fresh machine may say something else.
/// A judgment is about niwa: the scenario asserted something and the
/// machine answered, and asking a second machine would turn a real
/// failure into a coin toss. Everything else is the machine, the
/// connection to it or the runner's own bookkeeping, and any of those
/// may simply have been unlucky.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Judged,
    Machine,
}

/// What went wrong inside one step.
pub struct Trouble {
    pub happened: String,
    pub expected: String,
    /// The transcript, when the step had a terminal.
    pub seen: Option<String>,
    /// What to do about this trouble in particular, when running the
    /// scenario again is not the whole answer.
    pub next: Option<String>,
    pub origin: Origin,
}

impl Trouble {
    /// A trouble the machine or the connection to it may answer for.
    pub const fn plain(happened: String, expected: String) -> Self {
        Self {
            happened,
            expected,
            seen: None,
            next: None,
            origin: Origin::Machine,
        }
    }

    /// The same, for what the scenario asserted and the machine
    /// answered. No second machine overturns one of these.
    pub const fn judged(happened: String, expected: String) -> Self {
        Self {
            happened,
            expected,
            seen: None,
            next: None,
            origin: Origin::Judged,
        }
    }
}

/// One failed scenario, ready to print.
pub struct Failure {
    pub id: String,
    /// The step, and the word the scenario used for it.
    pub doing: String,
    pub trouble: Trouble,
    /// The scenario file as the reproduce line should spell it. A
    /// replayed scenario lives wherever it was given from, which is
    /// not always under `drills/scenarios`.
    pub source: PathBuf,
    /// Where the machine was left standing, as a person reaches it: a
    /// directory on this computer, or the commands that open a guest
    /// again.
    pub machine: Option<String>,
}

/// Enough of the transcript to place the failure, and short enough to
/// read without scrolling.
const TAIL_LINES: usize = 6;

impl Failure {
    pub fn render(&self) -> String {
        use std::fmt::Write as _;
        let mut report = format!(
            "✗ {} · {}\n  {}\n  {}\n",
            self.id, self.doing, self.trouble.happened, self.trouble.expected
        );
        if let Some(seen) = &self.trouble.seen {
            let lines: Vec<&str> = seen.lines().collect();
            let tail = lines.len().saturating_sub(TAIL_LINES);
            report.push_str("  the last of what the terminal showed:\n");
            for line in &lines[tail..] {
                let _ = writeln!(report, "    | {line}");
            }
        }
        if let Some(next) = &self.trouble.next {
            let _ = writeln!(report, "  {next}");
        }
        let _ = writeln!(
            report,
            "  reproduce: cargo run -q -p drills-runner --bin drills -- replay {}",
            self.source.display()
        );
        let _ = match &self.machine {
            Some(machine) => write!(report, "  the machine is kept at {machine}"),
            None => write!(report, "  no machine was built"),
        };
        report
    }
}

/// A contract that will not compile stops the run before a machine
/// is built, so no scenario reads it as a tool that failed.
///
/// The vocabulary is named on the third line rather than a line of
/// its own: the four questions are answered in order, and nothing
/// stands between two of them.
pub fn uncompiled(detail: &str) -> String {
    format!(
        "✗ compiling the contracts\n  \
         {detail}\n  \
         check the file against drills/contract.d.luau, then run the drills again\n  \
         nothing was touched"
    )
}

/// A file the runner could not read is a red gate, not a skip.
pub fn unreadable(path: &Path, detail: &str) -> String {
    format!(
        "✗ reading {}\n  \
         {detail}\n  \
         check the file against drills/scenario.d.luau, then run the drills again\n  \
         nothing was touched",
        path.display()
    )
}
