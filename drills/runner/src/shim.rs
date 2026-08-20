//! The tool a drill machine's niwa reaches instead of the real one.
//!
//! Every tool on a machine's PATH is a symlink to this binary, and
//! the name it was called as is the tool it answers for. It answers
//! from the machine's own compiled contracts, and refuses an
//! invocation no contract holds.
//!
//! The shim is niwa's child, so it cannot fail a scenario itself. It
//! writes what it did and what it refused into the machine's control
//! directory instead, where the runner reads it between steps and a
//! person reads it on a machine a failure kept.

mod inventory;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Serialize;

use inventory::{Entry, Inventory, Respond};

/// No tool niwa calls answers with this code: brew uses 1, security
/// 44 and 51, curl 22, git 128, xcode-select 2. So a 121 anywhere in
/// a transcript is this shim refusing and nothing else.
const REFUSED: u8 = 121;

/// A log line is one write on a handle opened for append. niwa
/// prefetches in parallel, so several shims can be appending at once,
/// and a write this size lands whole.
const LINE_LIMIT: usize = 4096;

fn main() -> ExitCode {
    let mut given = std::env::args();
    let program = given.next().unwrap_or_default();
    let args: Vec<String> = given.collect();
    let tool = Path::new(&program)
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());

    // A shim that finds no control directory is standing on a PATH
    // outside a drill machine, and never acts like the tool it is
    // named after.
    let Some(control) = control(&program) else {
        return refuse(&tool, &args, "no drill machine holds this shim", None);
    };
    let inventory = match read(&control.join("inventory.json")) {
        Ok(inventory) => inventory,
        Err(happened) => return refuse(&tool, &args, &happened, Some(&control)),
    };
    let matched: Vec<&Entry> = inventory
        .tools
        .iter()
        .filter(|held| held.name == tool)
        .flat_map(|held| &held.entries)
        .filter(|entry| entry.argv == args)
        .collect();
    match matched.as_slice() {
        [entry] => {
            append(&control.join("calls.log"), &call(&tool, &args, &entry.name));
            reply(&entry.respond)
        }
        [] => refuse(
            &tool,
            &args,
            &format!("drills/contracts/{tool}.luau holds no entry for it"),
            Some(&control),
        ),
        ambiguous => refuse(
            &tool,
            &args,
            &format!(
                "drills/contracts/{tool}.luau holds {} entries for it: {}",
                ambiguous.len(),
                ambiguous
                    .iter()
                    .map(|entry| entry.name.as_str())
                    .collect::<Vec<&str>>()
                    .join(", ")
            ),
            Some(&control),
        ),
    }
}

/// The machine's control directory: named outright, or the `drill`
/// beside the `bin` the shim was called from.
fn control(program: &str) -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("NIWA_DRILL_DIR") {
        return Some(PathBuf::from(named));
    }
    let directory = Path::new(program).parent()?.parent()?.join("drill");
    directory.is_dir().then_some(directory)
}

fn read(path: &Path) -> Result<Inventory, String> {
    let held = std::fs::read_to_string(path)
        .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
    serde_json::from_str(&held)
        .map_err(|error| format!("{} is not an inventory: {error}", path.display()))
}

/// What the entry says, on the streams the caller reads.
fn reply(respond: &Respond) -> ExitCode {
    print!("{}", respond.stdout);
    eprint!("{}", respond.stderr);
    let _ = std::io::stdout().flush();
    ExitCode::from(respond.exit)
}

/// The four questions, in order, and a durable copy of them.
///
/// niwa captures a child's stderr and may never print it, so the
/// screen alone is not enough: the record in the control directory is
/// what the runner reads between steps.
fn refuse(tool: &str, args: &[String], happened: &str, control: Option<&Path>) -> ExitCode {
    let asked = asked(tool, args);
    eprintln!("✗ niwa asked for: {asked}");
    eprintln!("  {happened}");
    eprintln!("  add the entry to drills/contracts/{tool}.luau, named and cited");
    eprintln!("  nothing was done: {tool} answered nothing and exited {REFUSED}");
    if let Some(control) = control {
        append(
            &control.join("violations.log"),
            &render(&Violation {
                tool,
                argv: args,
                happened,
                ms: now(),
            }),
        );
    }
    ExitCode::from(REFUSED)
}

/// The invocation as a person would retype it.
fn asked(tool: &str, args: &[String]) -> String {
    let mut asked = String::from(tool);
    for arg in args {
        asked.push(' ');
        asked.push_str(arg);
    }
    asked
}

/// One call, for the ordered ledger.
#[derive(Serialize)]
struct Call<'a> {
    tool: &'a str,
    argv: &'a [String],
    entry: &'a str,
    ms: u128,
    /// Set when the argv lost words to the line cap.
    truncated: bool,
}

/// One refusal, for the runner to read between steps.
#[derive(Serialize)]
struct Violation<'a> {
    tool: &'a str,
    argv: &'a [String],
    happened: &'a str,
    ms: u128,
}

/// A call's line, cut to the cap from the end of the argv. A cut line
/// still names the tool and the entry, which is what makes the ledger
/// worth reading.
fn call(tool: &str, args: &[String], entry: &str) -> String {
    let ms = now();
    let mut kept = args.len();
    loop {
        let line = render(&Call {
            tool,
            argv: &args[..kept],
            entry,
            ms,
            truncated: kept < args.len(),
        });
        if line.len() <= LINE_LIMIT || kept == 0 {
            return line;
        }
        kept -= 1;
    }
}

/// A record that will not render as JSON still gets a line: the
/// ledger's job is to say the call happened.
fn render<T: Serialize>(record: &T) -> String {
    serde_json::to_string(record).map_or_else(
        |_| String::from("{\"unrendered\":true}\n"),
        |json| json + "\n",
    )
}

/// Milliseconds since the epoch. Append order is the ledger's order;
/// this is what places a call against the rest of a run.
fn now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis())
}

/// One line, one write. A shim that cannot write its ledger still
/// answers the call: the record is a reading aid, never the contract.
fn append(path: &Path, line: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(spelled: &[&str]) -> Vec<String> {
        spelled.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_call_line_is_one_line_holding_the_argv() {
        let line = call("brew", &words(&["install", "hello"]), "install-formulae");
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        assert!(line.contains("\"install\",\"hello\""), "{line}");
        assert!(line.contains("\"truncated\":false"), "{line}");
    }

    #[test]
    fn a_long_argv_is_cut_to_the_cap_and_says_so() {
        let long = vec!["formula-with-a-long-name".to_string(); 500];
        let line = call("brew", &long, "install-formulae");
        assert!(line.len() <= LINE_LIMIT, "{} bytes", line.len());
        assert!(line.contains("\"truncated\":true"), "{line}");
    }

    #[test]
    fn an_invocation_reads_back_as_the_command() {
        assert_eq!(
            asked("scutil", &words(&["--get", "LocalHostName"])),
            "scutil --get LocalHostName"
        );
    }
}
