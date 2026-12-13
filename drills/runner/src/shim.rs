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
//!
//! Called by its own name with `--probe`, it answers for the machine
//! it stands on instead of for a tool. That is how a machine the
//! runner cannot read in process gets read: the same code, run where
//! the machine is.

mod inventory;
mod probe;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::{Read as _, Write as _};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

use serde::Serialize;

use inventory::{
    Answer, Behavior, Bindings, Call, Effect, Entry, Fixture, Forward, HAND, Inventory, Item, KILL,
    Predicate, Record, Respond, TAKEN, Tool, Violation, WOUND_READY, WOUND_RELEASED,
};

/// No tool niwa calls answers with this code: brew uses 1, security
/// 44 and 51, curl 22, git 128, xcode-select 2. So a 121 anywhere in
/// a transcript is this shim answering nothing: refusing an
/// invocation, or standing frozen at a wound until the run it belongs
/// to has been killed.
const REFUSED: u8 = 121;

/// A log line is one write on a handle opened for append. niwa
/// prefetches in parallel, so several shims can be appending at once,
/// and a write this size lands whole.
const LINE_LIMIT: usize = 4096;

/// How long a hanging tool waits. A hang scenario is the stub world's,
/// so this is past every deadline the stub world allows: its longest is
/// the one-minute install, and ninety seconds is past it. A hang ends
/// at niwa's own clock, never at the shim running out of patience.
const HANG: Duration = Duration::from_secs(90);

fn main() -> ExitCode {
    // `args()` panics on a non-UTF-8 argv, and a shim that panics
    // leaves the ledger without the line for the call it was made to
    // record — the call would then read as one niwa never made. So the
    // argv is read as `OsString` and spelled lossily: a call the
    // machine cannot spell cleanly is still recorded, or refused, but
    // never dropped in a panic.
    let mut given = std::env::args_os();
    let program = given
        .next()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let args: Vec<String> = given
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let tool = Path::new(&program)
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());

    // The probe is the shim's other role: it answers for the machine
    // it is standing on rather than for a tool. It comes first
    // because it is asked by name and never through a symlink, so no
    // machine's control directory is involved.
    if args == ["--probe"] {
        return probed();
    }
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
    match served(&control, &tool, &args) {
        Ok(code) => code,
        Err(happened) => refuse(&tool, &args, &happened, Some(&control)),
    }
}

/// Answer one question about the machine this shim is standing on:
/// the request as JSON on stdin, the answer as JSON on stdout.
///
/// The runner asks a machine it holds in process by calling the same
/// function directly, so a machine read in process and one read through
/// this shim answer with the same bytes. It is one probe crossing a
/// fork, not two readers agreeing. `probe.rs` holds the test that says
/// so.
fn probed() -> ExitCode {
    let mut asked = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut asked) {
        return unprobed(&format!("the request was not read: {error}"));
    }
    let request: probe::Request = match serde_json::from_str(&asked) {
        Ok(request) => request,
        Err(error) => return unprobed(&format!("`{}` is no request: {error}", asked.trim())),
    };
    match serde_json::to_string(&probe::answer(&request)) {
        Ok(answered) => {
            println!("{answered}");
            let _ = std::io::stdout().flush();
            ExitCode::SUCCESS
        }
        Err(error) => unprobed(&format!("the answer did not render: {error}")),
    }
}

/// The four questions, in order. A probe that cannot answer must
/// never print half an answer: the runner would read it as what the
/// machine holds.
fn unprobed(happened: &str) -> ExitCode {
    eprintln!("✗ answering for the machine this shim stands on");
    eprintln!("  {happened}");
    eprintln!("  ask again with one probe request as JSON on stdin");
    eprintln!("  nothing was done: the machine was not read");
    ExitCode::from(REFUSED)
}

/// Answer one invocation from the machine's contracts.
fn served(control: &Path, tool: &str, args: &[String]) -> Result<ExitCode, String> {
    let inventory = read(&control.join("inventory.json"))?;
    let hand = by_hand(control);
    let uid = uid(control).ok_or("the machine's own user id could not be read")?;
    // The scenario's own hand uses a forwarding tool the way a person
    // would, so its call is handed on whatever the argv. The ledger
    // still holds the line, marked as the hand's, and no entry or
    // wound is read for it. The marker stands for the whole step, so
    // a niwa the hand step starts is handed on the same way: only the
    // calls niwa makes outside a hand step are held to an entry.
    if hand
        && let Some(held) = inventory.tools.iter().find(|held| held.name == tool)
        && let Some(forward) = &held.forward
    {
        append(
            &control.join("calls.log"),
            &call(tool, args, None, None, step(control), hand),
        );
        return hand_on(
            control,
            forward,
            args,
            &facts(held, &Bindings::new(), uid, control),
        );
    }
    // The tool travels with the entry that matched. An entry only
    // matches when a contract names this tool, so a tool nothing
    // names and an argv nothing holds are one refusal, written once.
    let matched: Vec<(&Tool, &Entry, Bindings)> = inventory
        .tools
        .iter()
        .filter(|held| held.name == tool)
        .flat_map(|held| held.entries.iter().map(move |entry| (held, entry)))
        .filter_map(|(held, entry)| entry.binds(args).map(|bound| (held, entry, bound)))
        .collect();
    let (held, entry, bound) = match matched.as_slice() {
        [one] => one,
        [] => {
            return Err(format!(
                "drills/contracts/{tool}.luau holds no entry for it"
            ));
        }
        ambiguous => {
            return Err(format!(
                "drills/contracts/{tool}.luau holds {} entries for it: {}",
                ambiguous.len(),
                ambiguous
                    .iter()
                    .map(|(_, entry, _)| entry.name.as_str())
                    .collect::<Vec<&str>>()
                    .join(", ")
            ));
        }
    };
    let facts = facts(held, bound, uid, control);
    let step = step(control);
    let behavior = inventory
        .behaviors
        .iter()
        .find(|held| held.tool == tool && held.step == step && held.entries.contains(&entry.name))
        .map(|held| held.behavior);

    // The wound comes before everything the call would otherwise leave:
    // before the ledger line, before any effect, before the answer. A
    // frozen call leaves no trace of itself at all, so the machine and
    // the ledger both hold exactly the calls the wound allowed. Claiming
    // a number is the last thing that can go wrong before the line is
    // written, so a call that could not read its facts never takes one
    // and the count the wound rests on stays exact.
    if !hand
        && let Some(allowed) = wound(control)?
        && claim(control)? > allowed
    {
        return freeze(control, tool);
    }

    // The ledger line is written before the behavior acts, because a
    // behavior that never answers would otherwise leave no trace of
    // having fired.
    append(
        &control.join("calls.log"),
        &call(
            tool,
            args,
            Some(&entry.name),
            behavior.map(Behavior::spelled),
            step,
            hand,
        ),
    );

    match behavior {
        Some(Behavior::Slow { ms }) => std::thread::sleep(Duration::from_millis(ms)),
        Some(Behavior::Hang) => std::thread::sleep(HANG),
        Some(wounded) => return speak(held, wounded, &facts),
        None => {}
    }
    match (&entry.answer, &held.forward) {
        (Answer::Forward, Some(forward)) => hand_on(control, forward, args, &facts),
        _ => answer(held, entry, bound, &facts),
    }
}

/// Hand the call to the real program the contract forwards it to.
///
/// The machine's own environment stands, with the contract's set over
/// it and this machine's facts written in. The shim directory comes
/// off the PATH, as it does for a harvest, so nothing the program
/// spawns writes a line the ledger would read as a call niwa made.
fn hand_on(
    control: &Path,
    forward: &Forward,
    args: &[String],
    facts: &BTreeMap<String, String>,
) -> Result<ExitCode, String> {
    let bin = control
        .parent()
        .ok_or("the control directory has no machine")?
        .join("bin");
    let path = without(&bin, &std::env::var_os("PATH").unwrap_or_default())
        .map_err(|error| format!("the PATH without the shim directory did not join up: {error}"))?;
    let mut command = Command::new(&forward.program);
    command.args(args).env("PATH", path);
    for (name, value) in &forward.env {
        command.env(name, filled(value, facts)?);
    }
    let error = command.exec();
    Err(format!("{} did not start: {error}", forward.program))
}

/// How many calls this run may complete, when the runner armed a
/// wound for it.
fn wound(control: &Path) -> Result<Option<u32>, String> {
    let Ok(held) = std::fs::read_to_string(control.join(KILL)) else {
        return Ok(None);
    };
    held.trim()
        .parse()
        .map(Some)
        .map_err(|_| format!("the wound at {KILL} names no number of calls"))
}

/// Far past the calls any run makes — a scenario's niwa asks the
/// machine tens of times, not thousands — and short of a run looping
/// through the machine forever.
const CALL_CAP: u32 = 1024;

/// The number this call takes in its run's own sequence.
///
/// One file per call, created exclusively, so two shims running at
/// once never take one number and the lowest free number is always
/// the next one.
fn claim(control: &Path) -> Result<u32, String> {
    let taken = control.join(TAKEN);
    std::fs::create_dir_all(&taken)
        .map_err(|error| format!("{} could not be made: {error}", taken.display()))?;
    for number in 1..=CALL_CAP {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(taken.join(number.to_string()))
        {
            Ok(_) => return Ok(number),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("the call took no number: {error}")),
        }
    }
    Err(format!("this run has made more than {CALL_CAP} calls"))
}

/// How often a frozen call asks whether it has been let go. Five
/// milliseconds is far under what a person notices, and the wait
/// itself is what makes the wound exact: nothing niwa does can pass
/// this call while it stands here.
const RENDEZVOUS: Duration = Duration::from_millis(5);

/// Stand still until the runner has killed the run this call belongs
/// to, then answer nothing.
///
/// The report names the tool, because the frozen call leaves no other
/// trace. It is the only word that says where the wound landed, and
/// the runner holds a killed step to it.
///
/// The waiting is bounded for the same reason a hang is: a shim the
/// runner forgot must not outlive the drills. `HANG` is longer than
/// any deadline a drill machine allows.
fn freeze(control: &Path, tool: &str) -> Result<ExitCode, String> {
    // Written whole and moved into place, so the runner reading it
    // between polls never catches it half-written: an empty read would
    // pass the runner's guard as a call that named no tool.
    let reporting = control.join("wound-ready.part");
    std::fs::write(&reporting, tool)
        .and_then(|()| std::fs::rename(&reporting, control.join(WOUND_READY)))
        .map_err(|error| format!("the wound was not reported: {error}"))?;
    let released = control.join(WOUND_RELEASED);
    let until = std::time::Instant::now() + HANG;
    while std::time::Instant::now() < until {
        if released.exists() {
            return Ok(ExitCode::from(REFUSED));
        }
        std::thread::sleep(RENDEZVOUS);
    }
    Err("the runner never let this frozen call go".to_string())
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

/// The step the machine is on. The runner writes it before each step,
/// so a behavior covers one step and healing is nothing more than
/// that step passing.
fn step(control: &Path) -> u32 {
    std::fs::read_to_string(control.join("step"))
        .ok()
        .and_then(|held| held.trim().parse().ok())
        .unwrap_or(0)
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
    // One line, two ledgers. `calls.log` is the machine's own, and a
    // scenario reads it the same whether the call was answered from a
    // contract or passed on to the real tool: there is no entry to
    // name in the second case, and that absence is what the run's own
    // enforcement reads afterwards. `trace.log` is the harvest's, and
    // it is emptied between drills so a shape can name the drill that
    // produced it.
    let line = call(tool, args, None, None, step(control), by_hand(control));
    append(&control.join("trace.log"), &line);
    append(&control.join("calls.log"), &line);
    pass(&bin, tool, args)
}

/// Was this call the scenario's own hand rather than niwa's?
///
/// The runner writes the marker into the control directory before a
/// hand step and takes it away before every other one. It is a file the
/// runner owns rather than a variable in the step's own environment: the
/// step carries no flag it could drop to make its calls read as niwa's.
/// A tool niwa reaches from inside a hand command is marked too: the
/// marker stands for the whole step, and it is still work the scenario
/// asked for.
fn by_hand(control: &Path) -> bool {
    std::fs::read_to_string(control.join(HAND)).is_ok_and(|held| !held.trim().is_empty())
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
            eprintln!("  run cargo run -q -p drills-runner --bin drills -- harvest again");
            eprintln!("  nothing was done: the drill saw no niwa at all");
            return ExitCode::from(REFUSED);
        }
    };
    if let Err(error) = populate(bin, Path::new(&record.shim), &path) {
        eprintln!("✗ standing the drill's tools up as shims");
        eprintln!("  {} could not be filled: {error}", bin.display());
        eprintln!(
            "  run cargo run -q -p drills-runner --bin drills -- harvest again from a checkout you can write to"
        );
        eprintln!("  nothing was done: niwa never started");
        return ExitCode::from(REFUSED);
    }
    let mut ahead = OsString::from(bin);
    ahead.push(":");
    ahead.push(&path);
    let error = Command::new(&niwa).args(args).env("PATH", ahead).exec();
    eprintln!("✗ handing the run to niwa");
    eprintln!("  {} did not start: {error}", niwa.display());
    eprintln!(
        "  build the workspace, then run cargo run -q -p drills-runner --bin drills -- harvest again"
    );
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

/// Everything an answer may be written from: this machine's own
/// facts, the tool's single-word fixtures, and the words the
/// invocation bound. A canned number or path would be true on one
/// computer; these read the same for everybody who runs the drills.
///
/// The root is the directory the control directory stands in, which
/// is the whole stub machine: its home, its bin and its temporary
/// directory. The remotes stand beside it, shared with every other
/// machine of its scenario.
fn facts(tool: &Tool, bound: &Bindings, uid: u32, control: &Path) -> BTreeMap<String, String> {
    let mut facts = BTreeMap::new();
    facts.insert("uid".to_string(), uid.to_string());
    if let Some(root) = control.parent() {
        facts.insert("root".to_string(), root.display().to_string());
    }
    for (name, variable) in [
        ("home", "HOME"),
        ("brew_prefix", "HOMEBREW_PREFIX"),
        ("remotes", "NIWA_DRILL_REMOTES"),
        ("host", "NIWA_DRILL_HOST"),
        ("hardware", "NIWA_DRILL_HARDWARE"),
    ] {
        if let Some(held) = std::env::var_os(variable) {
            facts.insert(name.to_string(), held.to_string_lossy().into_owned());
        }
    }
    for (name, fixture) in &tool.fixtures {
        // A list is what a tool that answers with a list prints: one
        // word per line, and nothing at all when it holds none.
        facts.insert(
            name.clone(),
            match fixture {
                Fixture::Word(word) => word.clone(),
                Fixture::List(words) => words
                    .iter()
                    .flat_map(|word| [word.as_str(), "\n"])
                    .collect(),
            },
        );
    }
    for (label, words) in bound {
        if let [one] = words.as_slice() {
            facts.insert(label.clone(), one.clone());
        }
    }
    facts
}

/// What the entry says, with the machine's facts written in.
fn answer(
    tool: &Tool,
    entry: &Entry,
    bound: &Bindings,
    facts: &BTreeMap<String, String>,
) -> Result<ExitCode, String> {
    match &entry.answer {
        Answer::Says(clauses) => {
            let mut spoken = None;
            for clause in clauses {
                if holds(&clause.when, tool, facts)? {
                    spoken = Some(clause);
                    break;
                }
            }
            let clause = spoken.ok_or_else(|| format!("entry {} answered nothing", entry.name))?;
            for effect in &clause.effect {
                lay(effect, facts)
                    .map_err(|error| format!("entry {} left nothing: {error}", entry.name))?;
            }
            reply(&clause.respond, facts)
        }
        // A forwarded entry is handed on before it gets here. Reaching
        // this arm means the inventory and the loader disagree.
        Answer::Forward => Err(format!(
            "entry {} is forwarded, and drills/contracts/{}.luau names no forward program",
            entry.name, tool.name
        )),
        Answer::Each {
            label,
            split,
            clauses,
            ok,
            any_failed,
        } => {
            let words = bound
                .get(label)
                .ok_or_else(|| format!("entry {} binds no {label}", entry.name))?;
            let mut failed = false;
            let mut said = String::new();
            for word in words {
                let mut facts = facts.clone();
                let (head, tail) = cut(word, split.as_deref());
                facts.insert("item".to_string(), head);
                if split.is_some() {
                    facts.insert("item_tail".to_string(), tail.clone());
                }
                let mut spoken = None;
                for clause in clauses {
                    if holds(&clause.when, tool, &facts)? {
                        spoken = Some(clause);
                        break;
                    }
                }
                let Some(clause) = spoken else {
                    continue;
                };
                if let Some(separator) = split.as_deref() {
                    // A word with no separator has no tail, and a path
                    // built from an empty one names a directory with
                    // no name. The entry that asked for the tail says
                    // so out loud rather than laying that path.
                    if tail.is_empty() && names_the_tail(clause) {
                        return Err(format!(
                            "entry {} was asked about `{word}`, and this entry's answer names the half after `{separator}` · the word is `head{separator}tail`",
                            entry.name
                        ));
                    }
                }
                said.push_str(&filled(&clause.stderr, &facts)?);
                if clause.failed {
                    failed = true;
                    continue;
                }
                for effect in &clause.effect {
                    lay(effect, &facts)
                        .map_err(|error| format!("entry {} left no {word}: {error}", entry.name))?;
                }
            }
            eprint!("{said}");
            Ok(ExitCode::from(if failed { *any_failed } else { *ok }))
        }
    }
}

/// What the tool says when this scenario has wounded it. The words
/// are the tool's own, so no scenario spells out one tool's phrasing.
fn speak(
    tool: &Tool,
    behavior: Behavior,
    facts: &BTreeMap<String, String>,
) -> Result<ExitCode, String> {
    let named = behavior
        .refusal()
        .ok_or_else(|| format!("{} answers nothing", behavior.spelled()))?;
    let respond = tool
        .refusals
        .get(named)
        .ok_or_else(|| format!("drills/contracts/{}.luau holds no {named}", tool.name))?;
    reply(respond, facts)
}

fn holds(when: &Predicate, tool: &Tool, facts: &BTreeMap<String, String>) -> Result<bool, String> {
    match when {
        Predicate::Otherwise => Ok(true),
        Predicate::FixtureHolds { fixture, value } => {
            let wanted = filled(value, facts)?;
            Ok(
                matches!(tool.fixtures.get(fixture), Some(Fixture::List(held)) if held.contains(&wanted)),
            )
        }
        Predicate::Laid { path } => Ok(Path::new(&filled(path, facts)?).exists()),
    }
}

/// Does this clause's answer name the half after the separator?
///
/// An entry may split a word and answer about the head alone: an npm
/// package with no scope is one word, and its receipt is under that
/// word. Only a clause that spells `{item_tail}` needs the tail to be
/// there.
fn names_the_tail(clause: &Item) -> bool {
    const TAIL: &str = "{item_tail}";
    clause.stderr.contains(TAIL)
        || clause.effect.iter().any(|effect| match effect {
            Effect::Write { path, content } => path.contains(TAIL) || content.contains(TAIL),
            Effect::Remove { path } => path.contains(TAIL),
        })
}

/// The word an item clause answers about, and what the entry's
/// separator cuts off the end of it. A word holding no separator is
/// the whole head, and the tail is nothing.
fn cut(word: &str, split: Option<&str>) -> (String, String) {
    let Some((head, tail)) = split.and_then(|held| word.split_once(held)) else {
        return (word.to_string(), String::new());
    };
    (head.to_string(), tail.to_string())
}

/// A real install leaves a receipt, and niwa reads the receipt rather
/// than the installer's exit code. An effect is how a contract leaves
/// one, and how an uninstall takes it away again.
fn lay(effect: &Effect, facts: &BTreeMap<String, String>) -> Result<(), String> {
    match effect {
        Effect::Write { path, content } => {
            let path = PathBuf::from(filled(path, facts)?);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            std::fs::write(path, filled(content, facts)?).map_err(|error| error.to_string())
        }
        Effect::Remove { path } => {
            let path = PathBuf::from(filled(path, facts)?);
            // A path that is not there is already gone, which is what
            // an uninstall of something absent leaves behind.
            let Ok(held) = std::fs::symlink_metadata(&path) else {
                return Ok(());
            };
            if held.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            }
            .map_err(|error| error.to_string())
        }
    }
}

/// What the entry says, on the streams the caller reads, with this
/// machine's own facts in place of the words that name them.
fn reply(respond: &Respond, facts: &BTreeMap<String, String>) -> Result<ExitCode, String> {
    let stdout = filled(&respond.stdout, facts)?;
    let stderr = filled(&respond.stderr, facts)?;
    print!("{stdout}");
    eprint!("{stderr}");
    let _ = std::io::stdout().flush();
    Ok(ExitCode::from(respond.exit))
}

/// One piece of text with the machine's facts written into it.
///
/// One left-to-right scan, and a value written in is never scanned
/// again. A fact whose value spells another fact's name stays the
/// words that fact holds.
///
/// A `{name}` nothing answers stops the call. The contract loader
/// refuses those already, so reaching one here means the inventory
/// and the loader disagree, and a name that landed in a tool's output
/// would read as something the tool said.
fn filled(text: &str, facts: &BTreeMap<String, String>) -> Result<String, String> {
    let mut held = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        held.push_str(&rest[..open]);
        rest = &rest[open + 1..];
        let named = rest.find('}').map(|close| &rest[..close]);
        if let Some(name) = named {
            if let Some(value) = facts.get(name) {
                held.push_str(value);
                rest = &rest[name.len() + 1..];
                continue;
            }
            if inventory::names_a_fact(name) {
                return Err(format!("nothing on this machine answers {{{name}}}"));
            }
        }
        // A receipt's own JSON is braces, and none of it names a
        // fact. The brace is text, and the scan carries on inside it.
        held.push('{');
    }
    held.push_str(rest);
    Ok(held)
}

/// The four questions, in order, and a durable copy of them.
///
/// niwa captures a child's stderr and may never print it, so the
/// screen alone is not enough: the record in the control directory is
/// what the runner reads between steps.
fn refuse(tool: &str, args: &[String], happened: &str, control: Option<&Path>) -> ExitCode {
    let asked = asked(tool, args);
    // The caller may be niwa, the installer, or a config's own
    // command reaching an interior tool, and a shim cannot tell which.
    eprintln!("✗ the machine was asked for: {asked}");
    eprintln!("  {happened}");
    eprintln!(
        "  run cargo run -q -p drills-runner --bin drills -- harvest to propose the entry, then name and cite it"
    );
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

/// A call's line, cut to the cap from the end of the argv. A cut line
/// still names the tool and the entry, which is what makes the ledger
/// worth reading.
fn call(
    tool: &str,
    args: &[String],
    entry: Option<&str>,
    behavior: Option<&str>,
    step: u32,
    hand: bool,
) -> String {
    let ms = now();
    let mut kept = args.len();
    loop {
        let line = render(&Call {
            tool: tool.to_string(),
            argv: args[..kept].to_vec(),
            entry: entry.map(ToString::to_string),
            behavior: behavior.map(ToString::to_string),
            step,
            ms,
            truncated: kept < args.len(),
            hand,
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
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn words(spelled: &[&str]) -> Vec<String> {
        spelled.iter().map(ToString::to_string).collect()
    }

    fn machine(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect()
    }

    #[test]
    fn a_call_line_is_one_line_holding_the_argv() {
        let line = call(
            "brew",
            &words(&["install", "hello"]),
            Some("install-formulae"),
            None,
            3,
            false,
        );
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        assert!(line.contains("\"install\",\"hello\""), "{line}");
        assert!(line.contains("\"step\":3"), "{line}");
        assert!(line.contains("\"truncated\":false"), "{line}");
    }

    /// A behavior that never answers still leaves this line, which is
    /// what the runner holds it to having fired by.
    #[test]
    fn a_wounded_call_names_the_behavior_that_took_it() {
        let line = call(
            "brew",
            &words(&["install", "hello"]),
            Some("install-formulae"),
            Some("hold_lock"),
            3,
            false,
        );
        assert!(line.contains("\"behavior\":\"hold_lock\""), "{line}");
    }

    #[test]
    fn a_long_argv_is_cut_to_the_cap_and_says_so() {
        let long = vec!["formula-with-a-long-name".to_string(); 500];
        let line = call("brew", &long, Some("install-formulae"), None, 1, false);
        assert!(line.len() <= LINE_LIMIT, "{} bytes", line.len());
        assert!(line.contains("\"truncated\":true"), "{line}");
    }

    /// An entry may split a word and answer about the head alone, so
    /// only a clause that spells the tail is held to having one.
    #[test]
    fn the_clause_that_spells_the_tail_is_the_one_that_needs_it() {
        let laying = |path: &str| Item {
            when: Predicate::Otherwise,
            failed: false,
            stderr: String::new(),
            effect: vec![Effect::Write {
                path: path.to_string(),
                content: String::new(),
            }],
        };
        assert!(names_the_tail(&laying(
            "{home}/installs/{item}/{item_tail}"
        )));
        assert!(!names_the_tail(&laying("{home}/node_modules/{item}")));
    }

    #[test]
    fn a_response_carries_the_machines_own_facts() {
        let facts = machine(&[("uid", "502"), ("item", "hello"), ("version", "1.0.0")]);
        assert_eq!(filled("{uid}\n", &facts).unwrap(), "502\n");
        assert_eq!(
            filled("Cellar/{item}/{version}", &facts).unwrap(),
            "Cellar/hello/1.0.0"
        );
    }

    /// A receipt is JSON, and JSON is braces. Nothing is named that
    /// way, so nothing replaces it.
    #[test]
    fn a_brace_that_names_no_fact_is_left_alone() {
        let facts = machine(&[("uid", "502")]);
        assert_eq!(
            filled("{\"installed_on_request\":true}", &facts).unwrap(),
            "{\"installed_on_request\":true}"
        );
        assert_eq!(filled("a { b } c", &facts).unwrap(), "a { b } c");
        assert_eq!(filled("half {open", &facts).unwrap(), "half {open");
    }

    /// A package could be called anything, `{version}` included. What
    /// a fact holds is words, and the scan never reads them again.
    #[test]
    fn a_value_that_spells_another_fact_is_not_read_again() {
        let facts = machine(&[("item", "{version}"), ("version", "1.0.0")]);
        assert_eq!(
            filled("Cellar/{item}/{version}", &facts).unwrap(),
            "Cellar/{version}/1.0.0"
        );
    }

    /// A name nothing answers would land in a tool's output looking
    /// like the tool said it. It stops the call instead.
    #[test]
    fn a_name_no_fact_answers_stops_the_call() {
        let facts = machine(&[("uid", "502")]);
        let refused = filled("Cellar/{item}", &facts).unwrap_err();
        assert!(refused.contains("answers {item}"), "{refused}");
    }

    /// mise is told `node@lts`, and the tool and the version are two
    /// facts about one word. A word with no separator is all head.
    #[test]
    fn a_split_word_answers_as_two_facts() {
        assert_eq!(
            cut("node@lts", Some("@")),
            ("node".to_string(), "lts".to_string())
        );
        assert_eq!(cut("node", Some("@")), ("node".to_string(), String::new()));
        assert_eq!(
            cut("node@lts", None),
            ("node@lts".to_string(), String::new())
        );
    }

    /// A tool that answers with a list prints one word per line, and
    /// a list holding nothing prints nothing at all.
    #[test]
    fn a_list_fixture_is_a_stream_of_lines() {
        let tool = Tool {
            name: "brew".to_string(),
            fixtures: [
                (
                    "outdated".to_string(),
                    Fixture::List(vec!["neovim".to_string(), "ripgrep".to_string()]),
                ),
                ("nothing".to_string(), Fixture::List(Vec::new())),
            ]
            .into_iter()
            .collect(),
            refusals: BTreeMap::new(),
            entries: Vec::new(),
            knobs: Vec::new(),
            forward: None,
            interior: false,
        };
        let facts = facts(&tool, &Bindings::new(), 501, Path::new("/machine/drill"));
        assert_eq!(facts["outdated"], "neovim\nripgrep\n");
        assert_eq!(facts["nothing"], "");
    }

    /// The root is the whole machine, so a forwarded git told to look
    /// no higher than it never answers for a repository outside.
    #[test]
    fn the_root_is_where_the_control_directory_stands() {
        let tool = Tool {
            name: "git".to_string(),
            fixtures: BTreeMap::new(),
            refusals: BTreeMap::new(),
            entries: Vec::new(),
            knobs: Vec::new(),
            forward: None,
            interior: false,
        };
        let facts = facts(&tool, &Bindings::new(), 501, Path::new("/machine/drill"));
        assert_eq!(facts["root"], "/machine");
    }

    /// A marker is read when the call comes, so a hand step that lays
    /// one between two runs changes how the second is answered.
    #[test]
    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "`{home}` is a contract fact, which the shim writes in"
    )]
    fn a_marker_is_read_at_the_call() {
        let home = tempfile::tempdir().unwrap();
        let tool = Tool {
            name: "ioreg".to_string(),
            fixtures: BTreeMap::new(),
            refusals: BTreeMap::new(),
            entries: Vec::new(),
            knobs: Vec::new(),
            forward: None,
            interior: false,
        };
        let facts = machine(&[("home", &home.path().display().to_string())]);
        let marker = Predicate::Laid {
            path: "{home}/.marker".to_string(),
        };
        assert!(!holds(&marker, &tool, &facts).unwrap());
        std::fs::write(home.path().join(".marker"), "").unwrap();
        assert!(holds(&marker, &tool, &facts).unwrap());
    }

    /// Every call takes a number of its own, and the next call takes
    /// the next number. niwa prefetches in parallel, so two shims can
    /// be claiming at the same moment and neither may take the
    /// other's place in the run.
    #[test]
    fn each_call_takes_a_number_of_its_own() {
        let control = tempfile::tempdir().unwrap();
        assert_eq!(claim(control.path()).unwrap(), 1);
        assert_eq!(claim(control.path()).unwrap(), 2);
        assert_eq!(claim(control.path()).unwrap(), 3);
    }

    /// A machine with no wound armed counts nothing.
    #[test]
    fn a_machine_with_no_wound_allows_every_call() {
        let control = tempfile::tempdir().unwrap();
        assert_eq!(wound(control.path()).unwrap(), None);
        std::fs::write(control.path().join(KILL), "8\n").unwrap();
        assert_eq!(wound(control.path()).unwrap(), Some(8));
    }

    /// A real tool the shim hands a call to is handed a PATH with the
    /// shim directory taken out of it.
    ///
    /// That is what makes the ledger niwa's own surface: `curl` runs
    /// as itself, and whatever it spawns resolves past the machine's
    /// shims to the real tool, so no child of a real tool writes a
    /// line the enforcement would read as a call niwa made. The chain
    /// is the one `recording` walks: the control directory the shim
    /// found, the `bin` beside it, and the PATH without it.
    #[test]
    fn a_real_tool_is_handed_a_path_without_the_shims() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        for made in [&bin, &root.path().join("drill")] {
            std::fs::create_dir_all(made).unwrap();
        }
        let called = bin.join("curl");
        let found = control(&called.display().to_string()).expect("the machine holds the shim");
        assert_eq!(found, root.path().join("drill"));
        let ours = found.parent().unwrap().join("bin");
        assert_eq!(ours, bin);
        let path = OsString::from(format!("{}:/opt/homebrew/bin:/usr/bin:/bin", bin.display()));
        assert_eq!(
            without(&ours, &path).unwrap(),
            OsString::from("/opt/homebrew/bin:/usr/bin:/bin")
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
