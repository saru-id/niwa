//! Walk one scenario's steps against one throwaway machine.

use std::path::{Path, PathBuf};

use crate::contract::Contracts;
use crate::pty;
use crate::report::{Failure, Trouble};
use crate::sandbox::Sandbox;
use crate::scenario::{RunOptions, Scenario, Step};

/// Run every step in order, on a machine of this scenario's own. A
/// scenario that fails keeps its machine, so the state that produced
/// the failure is still there to read.
pub fn scenario(
    scenario: &Scenario,
    source: &Path,
    niwa: &Path,
    contracts: &Contracts,
) -> Result<(), String> {
    let sandbox = Sandbox::new(&scenario.id, contracts).map_err(|happened| {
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
    })?;
    for (index, step) in scenario.steps.iter().enumerate() {
        if let Err(trouble) = perform(step, &sandbox, niwa, &scenario.id) {
            return Err(Failure {
                id: scenario.id.clone(),
                doing: format!("step {} · {}", index + 1, spoken(step)),
                trouble,
                source: source.to_path_buf(),
                machine: Some(sandbox.keep()),
            }
            .render());
        }
    }
    Ok(())
}

/// The step as the scenario file writes it, so a report and the file
/// read the same.
fn spoken(step: &Step) -> String {
    match step {
        Step::Config(_) => "given.config".to_string(),
        Step::Run { command, .. } => format!("run \"{}\"", command.join(" ")),
        Step::File { path, present } => format!(
            "expect.file(\"{path}\"):{}()",
            if *present { "exists" } else { "absent" }
        ),
    }
}

fn perform(step: &Step, sandbox: &Sandbox, niwa: &Path, id: &str) -> Result<(), Trouble> {
    match step {
        Step::Config(source) => write_config(sandbox, source),
        Step::Run { command, options } => run(sandbox, niwa, command, options, id),
        Step::File { path, present } => assert_file(sandbox, path, *present),
    }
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
    niwa: &Path,
    command: &[String],
    options: &RunOptions,
    id: &str,
) -> Result<(), Trouble> {
    let mut spawned = sandbox.command(niwa);
    spawned.args(&command[1..]);
    let transcript = pty::converse(spawned, &options.tty, options.deadline)?;
    if let Some(name) = &options.snapshot {
        compare(id, name, sandbox, &transcript.text)?;
    }
    if transcript.code == options.exit {
        return Ok(());
    }
    Err(Trouble {
        happened: format!("it exited {}", transcript.code),
        expected: format!("the scenario expects exit {}", options.exit),
        seen: Some(transcript.text),
        next: None,
    })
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
