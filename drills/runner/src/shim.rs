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

use std::ffi::{OsStr, OsString};
use std::io::Write as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde::Serialize;

use inventory::{Entry, Inventory, Record, Respond, Violation};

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
    // A control directory holding `record.json` is a harvest rather
    // than a scenario: there is no inventory to answer from yet, and
    // the shim writes down what it was asked before passing it on.
    if let Some(record) = recorded(&control) {
        return recording(&control, &tool, &args, &record);
    }
    let inventory = match read(&control.join("inventory.json")) {
        Ok(inventory) => inventory,
        Err(happened) => return refuse(&tool, &args, &happened, Some(&control)),
    };
    let matched: Vec<&Entry> = inventory
        .tools
        .iter()
        .filter(|held| held.name == tool)
        .flat_map(|held| &held.entries)
        .filter(|entry| entry.holds(&args))
        .collect();
    let Some(uid) = uid(&control) else {
        return refuse(
            &tool,
            &args,
            "the machine's own user id could not be read",
            Some(&control),
        );
    };
    match matched.as_slice() {
        [entry] => {
            // The ledger is written for a reader other than the
            // runner, so a line carries the whole call rather than
            // the part the runner happens to read back. It is the one
            // record in this directory nothing here reads.
            append(
                &control.join("calls.log"),
                &call(&tool, &args, Some(&entry.name)),
            );
            reply(&entry.respond, uid)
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

fn recorded(control: &Path) -> Option<Record> {
    let held = std::fs::read_to_string(control.join("record.json")).ok()?;
    serde_json::from_str(&held).ok()
}

/// A harvest, in one of two roles. `niwa` is the wrapper: it runs
/// inside the drill's own environment and hands the run to the real
/// binary with the shim directory first on the PATH. Every other name
/// is a tool niwa reached that way.
///
/// A drill that copies the binary under test copies this shim, so the
/// wrapper role is reached by every such copy too, and the run still
/// lands on the real niwa.
fn recording(control: &Path, tool: &str, args: &[String], record: &Record) -> ExitCode {
    let Some(bin) = control.parent().map(|root| root.join("bin")) else {
        return refuse(tool, args, "the control directory has no machine", None);
    };
    if tool == "niwa" {
        return wrap(&bin, record, args);
    }
    append(&control.join("trace.log"), &call(tool, args, None));
    pass(&bin, tool, args)
}

/// The wrapper. The drill's own scrub has already run by the time
/// this starts, so the PATH here is the one niwa would have used, and
/// the shim directory goes in front of it.
fn wrap(bin: &Path, record: &Record, args: &[String]) -> ExitCode {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let niwa = match stand_in(record) {
        Ok(niwa) => niwa,
        Err(error) => {
            eprintln!("✗ putting the real binary in the shim's place");
            eprintln!("  {} could not be replaced: {error}", record.niwa);
            eprintln!("  run drills harvest again");
            eprintln!("  nothing was done: the drill saw no niwa at all");
            return ExitCode::from(REFUSED);
        }
    };
    if let Err(error) = populate(bin, Path::new(&record.shim), &path) {
        eprintln!("✗ standing the drill's tools up as shims");
        eprintln!("  {} could not be filled: {error}", bin.display());
        eprintln!("  run drills harvest again from a checkout you can write to");
        eprintln!("  nothing was done: niwa never started");
        return ExitCode::from(REFUSED);
    }
    let mut ahead = OsString::from(bin);
    ahead.push(":");
    ahead.push(&path);
    let error = Command::new(&niwa).args(args).env("PATH", ahead).exec();
    eprintln!("✗ handing the run to niwa");
    eprintln!("  {} did not start: {error}", niwa.display());
    eprintln!("  build the workspace, then run drills harvest again");
    eprintln!("  nothing was done: the drill saw no niwa at all");
    ExitCode::from(REFUSED)
}

/// The binary the wrapper hands the run to.
///
/// The harness's own wrapper is a symlink to the shim and hands over
/// directly. A copy is a drill that copied the binary under test, and
/// the copy puts the real binary in its own place first: what the
/// drill installed is then a niwa, so a verb that removes the binary
/// removes the copy, and the drill reads the same under a harvest as
/// it does without one. The running image survives the unlink; the
/// new file at the same path is what exec picks up.
///
/// Both paths are resolved before they are compared: macOS reports a
/// process's own path as the one it was launched by, and the harness
/// launches the wrapper through a symlink.
fn stand_in(record: &Record) -> std::io::Result<PathBuf> {
    let running = std::fs::canonicalize(std::env::current_exe()?)?;
    let shim = std::fs::canonicalize(&record.shim)?;
    if running == shim {
        return Ok(PathBuf::from(&record.niwa));
    }
    std::fs::remove_file(&running)?;
    std::fs::copy(&record.niwa, &running)?;
    Ok(running)
}

/// One symlink per executable name already on the PATH, so every
/// bare-name spawn niwa makes lands on a shim first. niwa's own name
/// is left out: a shim standing in for it would re-enter the wrapper
/// and never reach the binary.
fn populate(bin: &Path, shim: &Path, path: &OsStr) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(bin)?;
    for directory in std::env::split_paths(path) {
        let Ok(held) = std::fs::read_dir(&directory) else {
            continue;
        };
        for found in held.filter_map(Result::ok) {
            let name = found.file_name();
            if name == "niwa" {
                continue;
            }
            let runnable = std::fs::metadata(found.path())
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0);
            let link = bin.join(&name);
            if runnable && link.symlink_metadata().is_err() {
                let _ = std::os::unix::fs::symlink(shim, &link);
            }
        }
    }
    Ok(())
}

/// Hand the call to the tool the drill meant to run. The shim
/// directory comes off the PATH first, so the drill's own stubs run
/// as themselves and the `mkdir` and `echo` inside them are not
/// mistaken for calls niwa made.
fn pass(bin: &Path, tool: &str, args: &[String]) -> ExitCode {
    let path = match without(bin, &std::env::var_os("PATH").unwrap_or_default()) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("✗ handing {tool} back to the drill's own tools");
            eprintln!("  the PATH without the shim directory did not join up: {error}");
            eprintln!("  take the directory holding a colon off the PATH, then harvest again");
            eprintln!("  nothing was done: {tool} answered nothing and exited {REFUSED}");
            return ExitCode::from(REFUSED);
        }
    };
    let Some(real) = resolve(tool, &path) else {
        eprintln!("{tool}: command not found");
        // What a shell answers for a name it cannot resolve, so a
        // drill reads the same under harvest as it does without one.
        return ExitCode::from(127);
    };
    let error = Command::new(real).args(args).env("PATH", &path).exec();
    eprintln!("{tool}: {error}");
    ExitCode::from(126)
}

/// The PATH with the shim directory taken out, compared by resolved
/// path so a spelling of the same directory cannot slip through.
///
/// A list that will not join back into a PATH is a refusal rather
/// than the PATH as it came in: that one still leads with the shim
/// directory, and handing it back would send the tool straight into
/// the shim it was standing aside for.
fn without(bin: &Path, path: &OsStr) -> Result<OsString, std::env::JoinPathsError> {
    let ours = bin.canonicalize().unwrap_or_else(|_| bin.to_path_buf());
    let kept: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|held| held.canonicalize().unwrap_or_else(|_| held.clone()) != ours)
        .collect();
    std::env::join_paths(kept)
}

/// Find a program the way a shell would, and only that way. The same
/// walk `src/util/proc.rs` makes, so the shim resolves what niwa
/// would have resolved.
fn resolve(program: &str, path: &OsStr) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    std::env::split_paths(path)
        .map(|directory| directory.join(program))
        .find(|candidate| {
            std::fs::metadata(candidate)
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

/// The machine's user id, read as the owner of the home directory.
/// That is how `src/services.rs:gui_target` reads it, so `id -u` and
/// the launchd target a scenario sees name the same number on any
/// machine. The control directory answers when there is no home:
/// the runner builds it as the same user.
fn uid(control: &Path) -> Option<u32> {
    use std::os::unix::fs::MetadataExt as _;
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|home| std::fs::metadata(home).ok())
        .or_else(|| std::fs::metadata(control).ok())
        .map(|owned| owned.uid())
}

/// What the entry says, on the streams the caller reads, with this
/// machine's own facts in place of the words that name them.
fn reply(respond: &Respond, uid: u32) -> ExitCode {
    print!("{}", filled(&respond.stdout, uid));
    eprint!("{}", filled(&respond.stderr, uid));
    let _ = std::io::stdout().flush();
    ExitCode::from(respond.exit)
}

/// One line of a response with the machine's facts in it. `{uid}` is
/// the only fact so far, and it is here because a canned number would
/// be true on one computer: an entry that names it reads the same for
/// everybody who runs the drills.
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the braces are a contract's own spelling of a fact"
)]
fn filled(text: &str, uid: u32) -> String {
    text.replace("{uid}", &uid.to_string())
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
    eprintln!("  run drills harvest to propose the entry, then name and cite it");
    eprintln!("  nothing was done: {tool} answered nothing and exited {REFUSED}");
    if let Some(control) = control {
        append(
            &control.join("violations.log"),
            &render(&Violation {
                tool: tool.to_string(),
                argv: args.to_vec(),
                happened: happened.to_string(),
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

/// One call, for the ordered ledger and for a harvest's trace.
#[derive(Serialize)]
struct Call<'a> {
    tool: &'a str,
    argv: &'a [String],
    /// The entry that answered. A harvest has no inventory to answer
    /// from, and leaves this out.
    #[serde(skip_serializing_if = "Option::is_none")]
    entry: Option<&'a str>,
    ms: u128,
    /// Set when the argv lost words to the line cap.
    truncated: bool,
}

/// A call's line, cut to the cap from the end of the argv. A cut line
/// still names the tool and the entry, which is what makes the ledger
/// worth reading.
fn call(tool: &str, args: &[String], entry: Option<&str>) -> String {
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
        let line = call(
            "brew",
            &words(&["install", "hello"]),
            Some("install-formulae"),
        );
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        assert!(line.contains("\"install\",\"hello\""), "{line}");
        assert!(line.contains("\"truncated\":false"), "{line}");
    }

    #[test]
    fn a_long_argv_is_cut_to_the_cap_and_says_so() {
        let long = vec!["formula-with-a-long-name".to_string(); 500];
        let line = call("brew", &long, Some("install-formulae"));
        assert!(line.len() <= LINE_LIMIT, "{} bytes", line.len());
        assert!(line.contains("\"truncated\":true"), "{line}");
    }

    #[test]
    fn a_response_carries_the_machines_own_user_id() {
        assert_eq!(filled("{uid}\n", 502), "502\n");
        assert_eq!(
            filled("gui/{uid}/rs.niwa.watcher", 0),
            "gui/0/rs.niwa.watcher"
        );
    }

    #[test]
    fn an_invocation_reads_back_as_the_command() {
        assert_eq!(
            asked("scutil", &words(&["--get", "LocalHostName"])),
            "scutil --get LocalHostName"
        );
    }
}
