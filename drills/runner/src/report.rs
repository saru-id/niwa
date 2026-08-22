//! What a failed scenario says.
//!
//! Every report answers the same four questions in order: what was
//! being done, what happened, what to do next, and what state the
//! machine is in. What happened is more than one line: the line that
//! says it, the line that says what the scenario expected instead,
//! and, when there is a transcript to show, the tail of what the run
//! showed all belong to it. What to do next is always a command that
//! runs the same scenario again, so nobody has to rebuild it from the
//! report.

use std::path::{Path, PathBuf};

/// How a next step names the runner. The binary is not on the PATH:
/// `make drills` builds and runs the whole suite, and this is the raw
/// form that runs one verb by hand, which is what a person fixing a
/// single refusal wants.
pub const DRILLS: &str = "cargo run -q -p drills-runner --bin drills --";

/// Where a trouble came from.
///
/// It is what decides whether a fresh machine may say something else.
/// A judgment is about niwa: the scenario asserted something and the
/// machine answered, and asking a second machine would let a retry
/// overturn a real failure. Everything else is the machine, the
/// connection to it or the runner's own bookkeeping, and any of those
/// may simply have been unlucky.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A judgment about niwa: what the scenario asserted and the
    /// machine answered. No second machine overturns one of these.
    Niwa,
    Machine,
}

/// What went wrong inside one step.
pub struct Trouble {
    pub happened: String,
    pub expected: String,
    /// The transcript the step produced, when there is one to show. A
    /// piped step fills it too, not only one with a terminal.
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
            origin: Origin::Niwa,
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

/// How many transcript lines a failure shows. Six is enough to place
/// the failure and short enough to read without scrolling past the
/// report's other lines.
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
            report.push_str("  the last of what the run showed:\n");
            for line in &lines[tail..] {
                let _ = writeln!(report, "    | {line}");
            }
        }
        if let Some(next) = &self.trouble.next {
            let _ = writeln!(report, "  {next}");
        }
        let _ = writeln!(
            report,
            "  reproduce: {DRILLS} replay {}",
            self.source.display()
        );
        let _ = match &self.machine {
            Some(machine) => write!(report, "  the machine is kept at {machine}"),
            None => write!(report, "  no machine was built"),
        };
        report
    }
}

/// A refusal, answering the four questions in order: what was being
/// done, what happened, what to do next, and what state the machine is
/// left in. The mark leads the first line, so callers pass `doing`
/// without one, and every refusal in the runner is spelled the same
/// way through here.
pub fn refused(doing: &str, happened: &str, next: &str, state: &str) -> String {
    format!("✗ {doing}\n  {happened}\n  {next}\n  {state}")
}

/// A refusal from a gate that runs before anything is built, so the
/// machine is untouched. Most refusals are these: a command line read
/// wrong, a file that will not compile, a fact that does not hold, all
/// caught before the first machine.
pub fn refusal(doing: &str, happened: &str, next: &str) -> String {
    refused(doing, happened, next, "nothing was touched")
}

/// A contract that will not compile stops the run before a machine
/// is built, so no scenario reads it as a tool that failed.
///
/// The vocabulary is named on the third line rather than a line of
/// its own: the four questions are answered in order, and nothing
/// stands between two of them.
pub fn uncompiled(detail: &str) -> String {
    refusal(
        "compiling the contracts",
        detail,
        "check the file against drills/contract.d.luau, then run the drills again",
    )
}

/// A file the runner could not read is a red gate, not a skip.
pub fn unreadable(path: &Path, detail: &str) -> String {
    refusal(
        &format!("reading {}", path.display()),
        detail,
        "check the file against drills/scenario.d.luau, then run the drills again",
    )
}

#[cfg(test)]
mod tests {
    /// Every glyph is the literal character, so one refusal never
    /// reads ✗ two ways. This walks the crate's own sources and fails
    /// on the escaped spellings. The needles are built rather than
    /// written, so this file does not flag itself.
    #[test]
    fn no_source_spells_a_glyph_as_an_escape() {
        let escapes: [String; 3] = [
            format!("\\u{{{:x}}}", 0x2717u32),
            format!("\\u{{{:x}}}", 0x2713u32),
            format!("\\u{{{:x}}}", 0xb7u32),
        ];
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        walk(&src, &escapes, &mut offenders);
        assert!(offenders.is_empty(), "escaped glyphs in {offenders:?}");
    }

    fn walk(dir: &std::path::Path, escapes: &[String], offenders: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, escapes, offenders);
            } else if path.extension().is_some_and(|held| held == "rs")
                && let Ok(text) = std::fs::read_to_string(&path)
                && escapes.iter().any(|escape| text.contains(escape.as_str()))
            {
                offenders.push(path.display().to_string());
            }
        }
    }
}
