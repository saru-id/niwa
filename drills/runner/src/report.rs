//! What a failed scenario says.
//!
//! Every report answers the same four questions in order: what was
//! being done, what happened, what the scenario expected, and what to
//! do next. The last line is one command that runs the same scenario
//! again, so nobody has to reconstruct it from the report.

use std::path::{Path, PathBuf};

/// What went wrong inside one step.
pub struct Trouble {
    pub happened: String,
    pub expected: String,
    /// The transcript, when the step had a terminal.
    pub seen: Option<String>,
}

impl Trouble {
    pub const fn plain(happened: String, expected: String) -> Self {
        Self {
            happened,
            expected,
            seen: None,
        }
    }
}

/// One failed scenario, ready to print.
pub struct Failure {
    pub id: String,
    /// The step, and the word the scenario used for it.
    pub doing: String,
    pub trouble: Trouble,
    /// Where the machine was left standing, for reading afterwards.
    pub machine: Option<PathBuf>,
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
        if let Some(machine) = &self.machine {
            let _ = writeln!(report, "  the machine is kept at {}", machine.display());
        }
        let _ = write!(
            report,
            "  reproduce: cargo run -q -p drills-runner -- replay drills/scenarios/{}.luau",
            self.id
        );
        report
    }
}

/// A file the runner could not read is a red gate, not a skip.
pub fn unreadable(path: &Path, detail: &str) -> String {
    format!(
        "✗ reading {}\n  \
         {detail}\n  \
         a scenario says only the words drills/scenario.d.luau declares\n  \
         fix the file, then run the drills again",
        path.display()
    )
}
