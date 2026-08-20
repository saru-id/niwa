//! Walk one scenario's steps against one throwaway machine.

use std::path::{Path, PathBuf};

use crate::pty;
use crate::sandbox::Sandbox;
use crate::scenario::{RunOptions, Scenario, Step};

/// Run every step in order, on a machine of this scenario's own.
pub fn scenario(scenario: &Scenario, niwa: &Path) -> Result<(), String> {
    let sandbox = Sandbox::new(&scenario.id)?;
    for (index, step) in scenario.steps.iter().enumerate() {
        perform(step, &sandbox, niwa).map_err(|detail| format!("step {} · {detail}", index + 1))?;
    }
    Ok(())
}

fn perform(step: &Step, sandbox: &Sandbox, niwa: &Path) -> Result<(), String> {
    match step {
        Step::Config(source) => write_config(sandbox, source),
        Step::Run { command, options } => run(sandbox, niwa, command, options),
        Step::File { path, present } => assert_file(sandbox, path, *present),
    }
}

fn write_config(sandbox: &Sandbox, source: &str) -> Result<(), String> {
    let directory = sandbox.home().join(".config/niwa");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("given.config · {}: {error}", directory.display()))?;
    std::fs::write(directory.join("init.luau"), source)
        .map_err(|error| format!("given.config · {error}"))
}

fn run(
    sandbox: &Sandbox,
    niwa: &Path,
    command: &[String],
    options: &RunOptions,
) -> Result<(), String> {
    let spoken = command.join(" ");
    let mut spawned = sandbox.command(niwa);
    spawned.args(&command[1..]);
    let transcript = pty::converse(spawned, &options.tty, options.deadline)
        .map_err(|detail| format!("run \"{spoken}\" · {detail}"))?;
    if transcript.code == options.exit {
        return Ok(());
    }
    Err(format!(
        "run \"{spoken}\" · exited {}, and the scenario expects {} · the terminal showed:\n{}",
        transcript.code,
        options.exit,
        quoted(&transcript.text)
    ))
}

/// The transcript, indented and barred, so a report never reads as
/// though the runner itself printed those lines.
fn quoted(text: &str) -> String {
    use std::fmt::Write as _;
    text.lines().fold(String::new(), |mut quoted, line| {
        let _ = writeln!(quoted, "    | {line}");
        quoted
    })
}

fn assert_file(sandbox: &Sandbox, path: &str, present: bool) -> Result<(), String> {
    let resolved = resolve(sandbox.home(), path)?;
    // A link counts as present even when it dangles: the assertion is
    // about what niwa laid down, not about what it points at.
    let there = resolved.symlink_metadata().is_ok();
    match (present, there) {
        (true, false) => Err(format!("expect.file(\"{path}\") · it is not there")),
        (false, true) => Err(format!("expect.file(\"{path}\") · it is there")),
        _ => Ok(()),
    }
}

/// Only paths inside the scenario's home are assertable. An absolute
/// path would name the developer's machine, which no drill may touch.
fn resolve(home: &Path, path: &str) -> Result<PathBuf, String> {
    path.strip_prefix("~/").map_or_else(
        || {
            Err(format!(
                "expect.file(\"{path}\") · a path must start with ~/"
            ))
        },
        |rest| Ok(home.join(rest)),
    )
}
