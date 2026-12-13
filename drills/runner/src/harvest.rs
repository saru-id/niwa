//! `drills harvest`: run the shell drills with every tool on their
//! PATH standing in as a shim, and propose contract entries from what
//! niwa actually asked for.
//!
//! A proposal is never a contract. Harvest says what was seen and how
//! often; a person names each entry, cites the niwa code that makes
//! the call, and decides which words are placeholders.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::contract::Contracts;
use crate::inventory::Record;

/// How long one drill may take under a harvest. The slowest of them
/// holds a lock for thirty seconds to prove niwa refuses a held one;
/// five minutes is far past any of them and short of a run that has
/// wedged.
const DEADLINE: Duration = Duration::from_mins(5);

/// How often a running drill is asked whether it is done. A drill
/// costs seconds, so a twentieth of a second is under what anybody
/// notices and above the cost of one waitpid.
const POLL: Duration = Duration::from_millis(50);

/// One invocation shape, and where it came from.
pub struct Shape {
    tool: String,
    argv: Vec<String>,
    seen: usize,
    /// The drills, or the one scenario, that produced it.
    drills: Vec<String>,
    /// The inventoried entry that already holds it, when one does.
    entry: Option<String>,
}

/// One line of the trace, as the shim wrote it.
#[derive(Deserialize)]
struct Traced {
    tool: String,
    argv: Vec<String>,
}

/// Walk the shell drills with the shim in every tool's place.
///
/// `check` answers one question instead of writing proposals: is every
/// shape the drills produced either inventoried or written down as an
/// interior tool nothing inventories? That is what lets a harvest
/// stand in a gate. Everything niwa spawns is one of the two, so a new
/// spawn shows up here the day it lands.
pub fn run(into: &Path, niwa: &Path, contracts: &Contracts, check: bool) -> Result<(), String> {
    let root = tempfile::Builder::new()
        .prefix("drill-harvest-")
        .tempdir()
        .map_err(|error| refusal(&format!("the harvest machine was not built: {error}")))?;
    let wrapper = stand(root.path(), contracts.shim())?;
    let control = root.path().join("drill");
    let trace = control.join("trace.log");
    let bin = root.path().join("bin");

    let mut shapes: Vec<Shape> = Vec::new();
    let mut silent: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    // The harvest machine's own root is a fresh temporary path each run,
    // the same as the sandbox paths inside it.
    let varying = [root.path().display().to_string()];
    for drill in drills()? {
        let named = drill
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
        // Each drill gets the trace to itself, so a shape can name
        // the drills that produced it. The shim directory is rebuilt
        // with it: a name one drill stubs and the next does not must
        // not be reachable in the second.
        let _ = std::fs::remove_file(&trace);
        let _ = std::fs::remove_dir_all(&bin);
        // A drill that uninstalls niwa removes the copy; the next
        // drill gets a fresh one.
        std::fs::copy(niwa, root.path().join("niwa"))
            .map_err(|error| refusal(&format!("the binary was not copied: {error}")))?;
        let code = walk(&drill, &wrapper, &control)?;
        let calls = read(&trace)?;
        println!("  {named} · {} calls · exit {code}", calls.len());
        if code != 0 {
            failed.push(format!("{named} (exit {code})"));
        }
        if calls.is_empty() {
            silent.push(named.clone());
        }
        for call in calls {
            fold(&mut shapes, call, &named, &varying);
        }
    }
    for shape in &mut shapes {
        shape.entry = held_by(contracts, shape);
    }

    let unseen = never_seen(contracts, &shapes);
    if check {
        let exempt = crate::exempt::load(&Path::new(crate::REPO).join(crate::exempt::LIST))?;
        if let Some(stray) = unaccounted(&shapes, &exempt) {
            return Err(crate::report::refused(
                "harvesting the drills",
                &stray.happened(),
                &Unaccounted::next(),
                "nothing outside the harvest machine was touched",
            ));
        }
        if let Some(dead) = unreached(&shapes, &exempt) {
            return Err(dead);
        }
        if let Some(unnamed) = installer(contracts)? {
            return Err(unnamed);
        }
        println!("{} shapes · every one accounted for", shapes.len());
        for held in &exempt {
            println!(
                "  interior · {} {} · {} · {}",
                held.tool,
                held.argv.join(" "),
                held.drill,
                held.line
            );
        }
    } else {
        write(into, &shapes, &silent, &unseen)?;
        println!("{} shapes proposed into {}", shapes.len(), into.display());
    }
    short(&failed, &silent).map_or(Ok(()), Err)
}

/// The shapes nothing accounts for, ready to be reported by whoever
/// asked.
pub struct Unaccounted {
    stray: Vec<String>,
}

impl Unaccounted {
    /// What happened, as a person would retype the invocations.
    pub fn happened(&self) -> String {
        format!(
            "niwa asked for {}, and nothing holds {}",
            self.stray.join(", "),
            if self.stray.len() == 1 { "it" } else { "them" }
        )
    }

    /// The one way out, whichever gate found it.
    pub fn next() -> String {
        format!(
            "give each one a contract entry, or write it into {} as an interior tool nothing inventories",
            crate::exempt::LIST
        )
    }
}

/// Every shape no contract holds and no exemption names.
///
/// This is the whole of the enforcement, and both gates run it: `make
/// verify` over what the shell drills asked for, and a scenario over
/// the ledger its own machine kept. One function, so a shape that goes
/// red in one gate cannot pass the other.
pub fn unaccounted(shapes: &[Shape], exempt: &[crate::exempt::Exempt]) -> Option<Unaccounted> {
    let stray: Vec<String> = shapes
        .iter()
        .filter(|shape| shape.entry.is_none())
        .filter(|shape| !exempt.iter().any(|held| same(held, shape)))
        .map(|shape| {
            format!(
                "`{} {}` in {}",
                shape.tool,
                shape.argv.join(" "),
                shape.drills.join(", ")
            )
        })
        .collect();
    (!stray.is_empty()).then_some(Unaccounted { stray })
}

/// Is this written-down shape the shape this call took?
fn same(held: &crate::exempt::Exempt, shape: &Shape) -> bool {
    held.tool == shape.tool && held.argv == shape.argv
}

/// Every exemption no drill produces any more.
///
/// This is what keeps the list honest as drills retire. An exemption
/// nothing reaches excuses nothing, and it would go on standing
/// between a real shape and the gate above. It is the harvest's alone:
/// one scenario reaches a handful of tools, and holding the whole list
/// against one machine would call every other line dead.
fn unreached(shapes: &[Shape], exempt: &[crate::exempt::Exempt]) -> Option<String> {
    let dead: Vec<String> = exempt
        .iter()
        .filter(|held| !shapes.iter().any(|shape| same(held, shape)))
        .map(|held| {
            format!(
                "`{} {}` from {}",
                held.tool,
                held.argv.join(" "),
                held.drill
            )
        })
        .collect();
    (!dead.is_empty()).then(|| {
        crate::report::refused(
            "harvesting the drills",
            &format!(
                "{} names {}, and no drill asks for {} any more",
                crate::exempt::LIST,
                dead.join(", "),
                if dead.len() == 1 { "it" } else { "them" }
            ),
            "take the line out: the list shrinks as drills retire",
            "nothing outside the harvest machine was touched",
        )
    })
}

/// The installer, from the repository root. It is the only copy.
const INSTALLER: &str = "install.sh";

/// What the installer runs on itself.
///
/// A contract answers for a tool niwa or the installer asks the world
/// for. These are not that. They are the shell's own kit, reached to
/// move the installer's own temporary directory around, and a machine
/// resolves each of them past the shims to the real one in `/bin` or
/// `/usr/bin`. The boundary is stated in drills/contracts/README.md.
const INTERIOR: [&str; 10] = [
    "cat", "chmod", "grep", "mkdir", "mktemp", "mv", "printf", "rm", "sleep", "tee",
];

/// The shell's own words that a command follows. `until xcode-select
/// -p` runs one command, and the word before it is syntax. `time` is
/// not here: it runs the program after it, so `shell::WRAPPERS` steps
/// over it the way it steps over `env`.
const BEFORE: [&str; 14] = [
    "if", "then", "else", "elif", "fi", "while", "until", "do", "done", "case", "esac", "for",
    "in", "function",
];

/// The shell's own commands. Each takes the rest of the words as its
/// arguments, so nothing after one of these is a program: `trap 'rm
/// -rf x' EXIT` runs no tool called EXIT.
const BUILTINS: [&str; 15] = [
    "return", "exit", "set", "shift", "trap", "local", "read", "cd", "true", "false", "export",
    "unset", "[", "[[", ":",
];

/// Every tool `install.sh` names, held to having a contract entry.
///
/// The shell drills reach the installer through stubs of their own, so
/// a harvest never sees the calls it makes. That is why this pass is
/// static: what the installer spawns is written in the file, and a
/// tool that turns up there with no entry is a call the drills would
/// answer for with the developer's own machine.
fn installer(contracts: &Contracts) -> Result<Option<String>, String> {
    let path = Path::new(crate::REPO).join(INSTALLER);
    let source = std::fs::read_to_string(&path)
        .map_err(|error| refusal(&format!("{INSTALLER} could not be read: {error}")))?;
    let inventoried: Vec<&str> = contracts.inventoried().collect();
    let unnamed = unnamed(&source, &inventoried);
    Ok((!unnamed.is_empty()).then(|| {
        crate::report::refused(
            "harvesting the drills",
            &format!(
                "{INSTALLER} runs {}, and drills/contracts holds no entry for {}",
                unnamed.join(", "),
                if unnamed.len() == 1 { "it" } else { "them" },
            ),
            &format!(
                "give each one a contract file and an entry cited {INSTALLER}:<line>, or write it into {} as one of the shell's own",
                "drills/runner/src/harvest.rs's INTERIOR"
            ),
            "nothing outside the harvest machine was touched",
        )
    }))
}

/// Every tool this script runs that nothing accounts for, in the
/// order the script names them.
fn unnamed(source: &str, inventoried: &[&str]) -> Vec<String> {
    let defined = functions(source);
    let mut unnamed: Vec<String> = Vec::new();
    for name in spawned(source) {
        if inventoried.contains(&name.as_str())
            || INTERIOR.contains(&name.as_str())
            || defined.contains(&name.as_str())
            || unnamed.contains(&name)
        {
            continue;
        }
        unnamed.push(name);
    }
    unnamed
}

/// The functions the script defines for itself. They are commands the
/// shell resolves before it looks at the PATH at all, so no contract
/// answers for one.
fn functions(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter_map(|line| line.trim().split_once("()").map(|(name, _)| name))
        .filter(|name| !name.is_empty() && !name.contains(char::is_whitespace))
        .collect()
}

/// The name in command position of every command this script runs, in
/// the order it runs them.
fn spawned(source: &str) -> Vec<String> {
    let mut bare = String::new();
    for line in source.lines() {
        // A comment is prose, and the installer's prose names the
        // tools it talks about. Only a whole-line comment is cut: a
        // `#` inside a string is the marker the installer writes into
        // a shell profile.
        if !line.trim_start().starts_with('#') {
            bare.push_str(line);
        }
        bare.push('\n');
    }
    unquoted(&bare)
        .split(['\n', ';', '&', '|', '`', '(', ')', '{', '}'])
        .filter_map(|piece| leading(piece).map(ToString::to_string))
        .collect()
}

/// This script with its quoting taken out, so that what is left is the
/// words a shell would run.
///
/// Text inside quotes is dropped. The installer's own messages name
/// the tools they talk about, and a scan that read those would call
/// prose a command. A command substitution is a command wherever it
/// stands, quotes included, so its words are kept and a separator goes
/// either side of them. `$((` opens arithmetic rather than a command,
/// and what it holds is dropped with the rest of the expansions.
fn unquoted(source: &str) -> String {
    let mut bare = String::with_capacity(source.len());
    let mut held: Vec<Quoting> = Vec::new();
    let mut reading = source.chars().peekable();
    while let Some(character) = reading.next() {
        match held.last() {
            Some(Quoting::Single) => {
                if character == '\'' {
                    held.pop();
                }
            }
            Some(Quoting::Arithmetic) => {
                if character == ')' && reading.peek() == Some(&')') {
                    reading.next();
                    held.pop();
                }
            }
            Some(Quoting::Double) => match character {
                '"' => {
                    held.pop();
                }
                '$' => {
                    opens(&mut reading, &mut held, &mut bare);
                }
                _ => {}
            },
            // Inside a substitution, and outside every quote, the
            // shell reads words the same way.
            None | Some(Quoting::Sub) => match character {
                // A quoted span leaves a `$` behind it rather than
                // nothing at all. What stood there was one word, and
                // a word this scan cannot read is what stops it from
                // reading the word after as the name of a command.
                '\'' => {
                    held.push(Quoting::Single);
                    bare.push('$');
                }
                '"' => {
                    held.push(Quoting::Double);
                    bare.push('$');
                }
                '$' => {
                    if !opens(&mut reading, &mut held, &mut bare) {
                        bare.push('$');
                    }
                }
                ')' if matches!(held.last(), Some(Quoting::Sub)) => {
                    held.pop();
                    bare.push(';');
                }
                _ => bare.push(character),
            },
        }
    }
    bare
}

/// What a `$` opens: arithmetic, a command, or an expansion that is
/// none of this scan's business. It answers whether it opened
/// anything at all.
fn opens(
    reading: &mut std::iter::Peekable<std::str::Chars>,
    held: &mut Vec<Quoting>,
    bare: &mut String,
) -> bool {
    if reading.peek() != Some(&'(') {
        return false;
    }
    reading.next();
    if reading.peek() == Some(&'(') {
        reading.next();
        held.push(Quoting::Arithmetic);
        return true;
    }
    held.push(Quoting::Sub);
    bare.push(';');
    true
}

/// What the reader is standing inside.
enum Quoting {
    Single,
    Double,
    Sub,
    Arithmetic,
}

/// The program one command runs, past everything a shell reads before
/// it.
///
/// A word holding `$` ends the reading: the shell resolves a name this
/// scan cannot know, and the one the installer builds that way is the
/// path to the binary it laid down itself. A `!` negates a pipeline's
/// status and is not part of the program's name, so it is trimmed off
/// the front of each word.
fn leading(piece: &str) -> Option<&str> {
    crate::shell::program(
        piece
            .split_ascii_whitespace()
            .map(|word| word.trim_start_matches('!')),
        |word| {
            if word.contains('$') {
                return crate::shell::Reading::Stops;
            }
            // An option, a redirection, a glob and a number are all
            // words a shell reads in a command and none of them is its
            // name.
            if word.starts_with('-')
                || word.contains(['<', '>', '*', '?'])
                || !word.contains(|held: char| held.is_ascii_alphabetic())
            {
                return crate::shell::Reading::Before;
            }
            let name = crate::shell::resolved(word);
            if BUILTINS.contains(&name) {
                return crate::shell::Reading::Stops;
            }
            if BEFORE.contains(&name) {
                return crate::shell::Reading::Before;
            }
            crate::shell::Reading::Program
        },
    )
    .map(crate::shell::resolved)
}

/// A drill that failed and a drill that recorded nothing are the two
/// ways a harvest can be short of the truth, and both are refusals: a
/// proposal built from half a run reads as a complete inventory.
fn short(failed: &[String], silent: &[String]) -> Option<String> {
    let mut refusals = Vec::new();
    if !failed.is_empty() {
        refusals.push(crate::report::refused(
            "harvesting the drills",
            &format!("{} did not pass", failed.join(", ")),
            "run that drill on its own and fix it, then harvest again",
            "the proposals were written; they stop where that drill stopped",
        ));
    }
    if !silent.is_empty() {
        refusals.push(crate::report::refused(
            "harvesting the drills",
            &format!("{} recorded no call at all", silent.join(", ")),
            "read the drill: interposition rests on NIWA_BIN surviving its own scrub",
            "the proposals were written; they are short by whatever that drill reaches",
        ));
    }
    (!refusals.is_empty()).then(|| refusals.join("\n"))
}

/// The harvest machine: a control directory saying which binary the
/// wrapper hands the run to, an empty bin the wrapper fills, and the
/// wrapper itself under a name that makes the shim take that role.
fn stand(root: &Path, shim: &Path) -> Result<PathBuf, String> {
    let control = root.join("drill");
    for directory in [&control, &root.join("bin"), &root.join("wrap")] {
        std::fs::create_dir_all(directory)
            .map_err(|error| refusal(&format!("the harvest machine was not built: {error}")))?;
    }
    let record = serde_json::to_string(&Record {
        // The drills hand over to a copy inside the harvest machine,
        // never to the checkout's own build: `niwa uninstall` removes
        // the binary it is running as, and the developer's build must
        // survive a harvest.
        niwa: root.join("niwa").display().to_string(),
        shim: shim.display().to_string(),
    })
    .map_err(|error| refusal(&format!("the record did not render: {error}")))?;
    std::fs::write(control.join("record.json"), record)
        .map_err(|error| refusal(&format!("the record was not written: {error}")))?;
    let wrapper = root.join("wrap/niwa");
    std::os::unix::fs::symlink(shim, &wrapper)
        .map_err(|error| refusal(&format!("the wrapper was not linked: {error}")))?;
    Ok(wrapper)
}

/// Every shell drill, in order.
fn drills() -> Result<Vec<PathBuf>, String> {
    let directory = Path::new(crate::REPO).join("drills");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&directory)
        .map_err(|error| {
            refusal(&format!(
                "{} could not be read: {error}",
                directory.display()
            ))
        })?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|held| held == "sh")
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(|first: char| first.is_ascii_digit()))
        })
        .collect();
    found.sort();
    Ok(found)
}

/// One drill, under a deadline like everything else the drills spawn.
/// Its own output is dropped; a failure still reaches the screen on
/// stderr, which is where a drill reports one.
///
/// `NIWA_DRILL_DIR` is on `lib.sh`'s allowlist for this: a drill that
/// copies the binary under test copies the shim, and a copy has no
/// control directory beside it to find.
fn walk(drill: &Path, wrapper: &Path, control: &Path) -> Result<i32, String> {
    let mut child = Command::new("/bin/sh")
        .arg(drill)
        .env("NIWA_BIN", wrapper)
        .env("NIWA_DRILL_DIR", control)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|error| refusal(&format!("{} did not start: {error}", drill.display())))?;
    let deadline = Instant::now() + DEADLINE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.code().unwrap_or(-1)),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(refusal(&format!(
                    "{} ran past {} seconds and was killed",
                    drill.display(),
                    DEADLINE.as_secs()
                )));
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(refusal(&format!("{} was lost: {error}", drill.display())));
            }
        }
    }
}

/// What the drill's niwa asked for. A trace file that is not there is
/// a drill that asked for nothing, which the caller reports.
///
/// A line that will not read back is a red gate, not a call dropped in
/// silence: the trace is the runner's own wrapper writing, so a line it
/// cannot parse is a bug in the harness, and a harvest that passed over
/// it would call a drill clean on a trace it only partly read. This is
/// the stance `calls::read` takes over the call ledger.
fn read(trace: &Path) -> Result<Vec<Traced>, String> {
    let held = match std::fs::read_to_string(trace) {
        Ok(held) => held,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(refusal(&format!(
                "{} could not be read: {error}",
                trace.display()
            )));
        }
    };
    let mut traced = Vec::new();
    for line in held.lines() {
        traced.push(serde_json::from_str::<Traced>(line).map_err(|error| {
            refusal(&format!(
                "{} holds a line that is not a traced call: {error}",
                trace.display()
            ))
        })?);
    }
    Ok(traced)
}

/// The shapes one machine's own call ledger holds, as the check above
/// reads them.
///
/// A call the scenario's own hand made is left out by `calls::read`
/// before this sees it: what the scenario did to the machine around
/// niwa is the scenario's, and no contract answers for it.
pub fn folded(
    ledger: &[crate::inventory::Call],
    contracts: &Contracts,
    from: &str,
    varying: &[String],
) -> Vec<Shape> {
    let mut shapes = Vec::new();
    for call in ledger {
        fold(
            &mut shapes,
            Traced {
                tool: call.tool.clone(),
                argv: call.argv.clone(),
            },
            from,
            varying,
        );
    }
    for shape in &mut shapes {
        shape.entry = held_by(contracts, shape);
    }
    shapes
}

fn fold(shapes: &mut Vec<Shape>, call: Traced, drill: &str, varying: &[String]) {
    let argv: Vec<String> = call
        .argv
        .iter()
        .map(|word| generalized(word, varying))
        .collect();
    if let Some(held) = shapes
        .iter_mut()
        .find(|held| held.tool == call.tool && held.argv == argv)
    {
        held.seen += 1;
        if !held.drills.iter().any(|named| named == drill) {
            held.drills.push(drill.to_string());
        }
        return;
    }
    shapes.push(Shape {
        tool: call.tool,
        argv,
        seen: 1,
        drills: vec![drill.to_string()],
        entry: None,
    });
}

/// The words that can never be right as a literal. A drill's sandbox
/// is whatever `mktemp -d` handed it, so every path inside one is
/// different on the next run. Everything else is left as it was read:
/// which words are placeholders is a judgment, made once, in the
/// review that turns a proposal into a contract.
///
/// `varying` is the machine's own root and home, which are a fresh path
/// on every run the way a sandbox is. On a runner the home is
/// `/Users/runner`, which no temporary prefix covers, so a word holding
/// it is generalized against it too.
fn generalized(word: &str, varying: &[String]) -> String {
    for temporary in [
        "/private/var/folders/",
        "/var/folders/",
        "/private/tmp/",
        "/tmp/",
    ] {
        if let Some(at) = word.find(temporary) {
            return format!("{}{{path}}", &word[..at]);
        }
    }
    for place in varying {
        if !place.is_empty()
            && let Some(at) = word.find(place.as_str())
        {
            return format!("{}{{path}}", &word[..at]);
        }
    }
    word.to_string()
}

/// The inventoried entry that already answers this shape.
fn held_by(contracts: &Contracts, shape: &Shape) -> Option<String> {
    contracts
        .tools()
        .iter()
        .filter(|tool| tool.name == shape.tool)
        .flat_map(|tool| &tool.entries)
        .find(|entry| entry.binds(&shape.argv).is_some())
        .map(|entry| entry.name.clone())
}

/// Entries the drills never reached. Dead inventory is a claim about
/// niwa that nothing holds up any more.
fn never_seen(contracts: &Contracts, shapes: &[Shape]) -> Vec<String> {
    let mut unseen = Vec::new();
    for tool in contracts.tools() {
        for entry in &tool.entries {
            if !shapes
                .iter()
                .any(|shape| shape.tool == tool.name && entry.binds(&shape.argv).is_some())
            {
                unseen.push(format!(
                    "{}:{} · `{}`",
                    tool.name,
                    entry.name,
                    crate::contract::spelled(entry)
                ));
            }
        }
    }
    unseen
}

fn write(
    into: &Path,
    shapes: &[Shape],
    silent: &[String],
    unseen: &[String],
) -> Result<(), String> {
    std::fs::create_dir_all(into)
        .map_err(|error| refusal(&format!("{} was not made: {error}", into.display())))?;
    let summary = into.join("contract-harvest.md");
    std::fs::write(&summary, markdown(shapes, silent, unseen))
        .map_err(|error| refusal(&format!("{} was not written: {error}", summary.display())))?;
    for tool in tools(shapes) {
        let proposals: Vec<&Shape> = shapes
            .iter()
            .filter(|shape| shape.tool == tool && shape.entry.is_none())
            .collect();
        if proposals.is_empty() {
            continue;
        }
        let file = into.join(format!("{tool}.luau.proposed"));
        std::fs::write(&file, proposed(&tool, &proposals))
            .map_err(|error| refusal(&format!("{} was not written: {error}", file.display())))?;
    }
    Ok(())
}

/// Every tool a shape names, sorted and deduped, so a re-run reads as
/// a diff of the last one rather than depending on the order the
/// drills ran.
fn tools(shapes: &[Shape]) -> Vec<String> {
    let mut named: Vec<String> = shapes.iter().map(|shape| shape.tool.clone()).collect();
    named.sort();
    named.dedup();
    named
}

fn markdown(shapes: &[Shape], silent: &[String], unseen: &[String]) -> String {
    use std::fmt::Write as _;
    let mut page = String::from(
        "# Contract harvest\n\n\
         What niwa asked the world for, over every shell drill. One line\n\
         per distinct invocation shape: the shape, how often it was seen,\n\
         the drills that produced it, and the contract entry that already\n\
         holds it. A shape marked `new` has no entry yet.\n\n",
    );
    let _ = writeln!(
        page,
        "{} tools · {} shapes · {} already inventoried\n",
        tools(shapes).len(),
        shapes.len(),
        shapes.iter().filter(|shape| shape.entry.is_some()).count()
    );
    for tool in tools(shapes) {
        let _ = writeln!(page, "## {tool}\n");
        for shape in shapes.iter().filter(|shape| shape.tool == tool) {
            let _ = writeln!(
                page,
                "- `{}` · seen {} · {} · {}",
                shape.argv.join(" "),
                shape.seen,
                shape.drills.join(", "),
                shape.entry.as_deref().unwrap_or("new")
            );
        }
        page.push('\n');
    }
    if !unseen.is_empty() {
        let _ = writeln!(
            page,
            "## Inventoried and never seen\n\n{}\n",
            unseen
                .iter()
                .map(|named| format!("- {named}"))
                .collect::<Vec<String>>()
                .join("\n")
        );
    }
    if !silent.is_empty() {
        let _ = writeln!(
            page,
            "## Drills that recorded nothing\n\n{}\n",
            silent
                .iter()
                .map(|named| format!("- {named}"))
                .collect::<Vec<String>>()
                .join("\n")
        );
    }
    page
}

fn proposed(tool: &str, shapes: &[&Shape]) -> String {
    use std::fmt::Write as _;
    let mut file = format!(
        "--!strict\n\
         -- Proposed by drills harvest, and not a contract yet. Name every\n\
         -- entry, cite the niwa code that makes the call, and decide which\n\
         -- words are placeholders before this becomes\n\
         -- drills/contracts/{tool}.luau.\n\
         return contract {{\n\
         \ttool = \"{tool}\",\n\n\
         \tentries = {{\n"
    );
    for (number, shape) in shapes.iter().enumerate() {
        let argv = shape
            .argv
            .iter()
            .map(|word| format!("\"{}\"", word.escape_default()))
            .collect::<Vec<String>>()
            .join(", ");
        let _ = write!(
            file,
            "\t\t-- seen {} times, in {}\n\
             \t\tentry {{\n\
             \t\t\tname = \"TODO-{}\",\n\
             \t\t\tcite = \"TODO\",\n\
             \t\t\targv = {{ {argv} }},\n\
             \t\t\trespond = {{ exit = 0 }},\n\
             \t\t}},\n",
            shape.seen,
            shape.drills.join(", "),
            number + 1
        );
    }
    file.push_str("\t},\n}\n");
    file
}

/// The four questions, in order, for anything that stops a harvest.
fn refusal(happened: &str) -> String {
    crate::report::refused(
        "harvesting the drills",
        happened,
        &format!("fix that, then run {} harvest again", crate::report::DRILLS),
        "nothing outside the harvest machine was touched",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sandbox_path_is_proposed_as_a_placeholder() {
        assert_eq!(
            generalized("/var/folders/ab/cd/T/tmp.9/home", &[]),
            "{path}"
        );
        assert_eq!(
            generalized("--prefix=/private/var/folders/ab/brew", &[]),
            "--prefix={path}"
        );
        // The machine's own home is generalized against too: on a
        // runner it is `/Users/runner`, which no temporary prefix holds.
        assert_eq!(
            generalized(
                "--prefix=/Users/runner/work/niwa/root",
                &["/Users/runner/work/niwa".to_string()]
            ),
            "--prefix={path}"
        );
    }

    #[test]
    fn every_other_word_is_left_for_a_person_to_judge() {
        assert_eq!(generalized("install", &[]), "install");
        assert_eq!(
            generalized("gui/501/id.saru.niwa", &[]),
            "gui/501/id.saru.niwa"
        );
    }

    /// A trace that is not there is a drill that asked for nothing; a
    /// trace holding a line that will not read back is a red gate, not a
    /// call passed over in silence.
    #[test]
    fn a_trace_is_absent_or_strict_never_partly_read() {
        let dir = tempfile::tempdir().unwrap();
        let absent = dir.path().join("no-trace.jsonl");
        assert!(read(&absent).unwrap().is_empty());

        let good = dir.path().join("good.jsonl");
        std::fs::write(&good, "{\"tool\":\"brew\",\"argv\":[\"install\"]}\n").unwrap();
        assert_eq!(read(&good).unwrap().len(), 1);

        let bad = dir.path().join("bad.jsonl");
        std::fs::write(&bad, "not a traced call\n").unwrap();
        let refusal = read(&bad).err().expect("a malformed trace is a Trouble");
        assert!(refusal.contains("not a traced call"), "{refusal}");
    }

    /// The repository root, as `main.rs` fixes it.
    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    fn source() -> String {
        std::fs::read_to_string(Path::new(REPO).join(INSTALLER)).unwrap_or_default()
    }

    fn inventoried() -> Vec<String> {
        Contracts::load(&Path::new(REPO).join("drills/contracts"), PathBuf::new())
            .unwrap_or_else(|refusal| panic!("{refusal}"))
            .inventoried()
            .map(ToString::to_string)
            .collect()
    }

    /// Freeze: every tool the installer runs is inventoried or is one
    /// of the shell's own. The drills reach the installer through
    /// stubs of their own, so this static pass is the only thing that
    /// sees a tool it grew.
    #[test]
    fn every_tool_the_installer_runs_is_accounted_for() {
        let held = inventoried();
        let named: Vec<&str> = held.iter().map(String::as_str).collect();
        assert_eq!(unnamed(&source(), &named), Vec::<String>::new());
    }

    /// The gate itself: a tool the installer did not run yesterday is
    /// red today, whether or not any drill reaches it.
    #[test]
    fn a_tool_the_installer_grows_is_red() {
        let held = inventoried();
        let named: Vec<&str> = held.iter().map(String::as_str).collect();
        let grown = source().replace("shasum -a 256 -c", "notarytool -a 256 -c");
        assert_eq!(unnamed(&grown, &named), ["notarytool"]);
    }

    /// The installer's prose names the tools it talks about, and its
    /// own messages hold the separators a shell reads. Neither is a
    /// command, and a substitution is one wherever it stands.
    #[test]
    fn the_reader_reads_commands_and_never_prose() {
        assert_eq!(
            spawned("# curl is what this fetches with\n"),
            Vec::<String>::new()
        );
        assert_eq!(
            spawned("fail \"niwa is a macOS tool; this is $(uname -s)\"\n"),
            ["fail", "uname"]
        );
        assert_eq!(spawned("ARCH=\"$(uname -m)\"\n"), ["uname"]);
        assert_eq!(spawned("waited=$((waited + 10))\n"), Vec::<String>::new());
        assert_eq!(spawned("grep -qs '# added by niwa' \"$RC\"\n"), ["grep"]);
    }

    /// A path resolves to the name at the end of it, a wrapper stands
    /// aside for what it runs, and a name the script builds while it
    /// runs is a name this cannot read.
    #[test]
    fn the_reader_finds_the_name_a_path_would_resolve() {
        assert_eq!(leading("/usr/bin/shasum -a 256"), Some("shasum"));
        assert_eq!(leading("sudo -n xcode-select -p"), Some("xcode-select"));
        assert_eq!(leading("NONINTERACTIVE=1 brew install jq"), Some("brew"));
        assert_eq!(leading("\"$HOME/.local/bin/niwa\" apply"), None);
        assert_eq!(leading("[ -n \"$CONFIG\" ]"), None);
    }

    /// The function a script defines for itself is resolved before the
    /// PATH is looked at, so no contract answers for one.
    #[test]
    fn a_function_the_script_defines_is_not_a_tool() {
        assert_eq!(
            functions("main() {\nsay() { printf x; }\n"),
            ["main", "say"]
        );
    }

    fn contracts() -> Contracts {
        Contracts::load(&Path::new(REPO).join("drills/contracts"), PathBuf::new())
            .unwrap_or_else(|refusal| panic!("{refusal}"))
    }

    fn asked(tool: &str, argv: &[&str]) -> crate::inventory::Call {
        crate::inventory::Call {
            tool: tool.to_string(),
            argv: argv.iter().map(ToString::to_string).collect(),
            entry: None,
            behavior: None,
            step: 1,
            ms: 0,
            truncated: false,
            hand: false,
        }
    }

    /// The enforcement, asked of one machine's own ledger instead of
    /// the drills': a call a contract answers for is held, and a call
    /// nothing answers for is named with the scenario that made it.
    #[test]
    fn a_ledger_naming_a_tool_nothing_holds_is_unaccounted() {
        let ledger = [asked("uname", &["-m"]), asked("notarytool", &["submit"])];
        let shapes = folded(&ledger, &contracts(), "a-scenario", &[]);
        let stray = unaccounted(&shapes, &[]).unwrap();
        let happened = stray.happened();
        assert!(
            happened.contains("`notarytool submit` in a-scenario"),
            "{happened}"
        );
        assert!(!happened.contains("uname"), "{happened}");
        assert!(Unaccounted::next().contains(crate::exempt::LIST));
    }

    /// A shape written down as one a config's own command reached is
    /// accounted for wherever it turns up, the drills and a scenario's
    /// machine alike. So is a shape an interior contract holds, with
    /// nothing written down.
    #[test]
    fn a_ledger_holding_only_written_down_shapes_is_accounted_for() {
        let ledger = [asked("pbcopy", &["-pboard", "general"])];
        let shapes = folded(&ledger, &contracts(), "a-scenario", &[]);
        let exempt = [crate::exempt::Exempt {
            tool: "pbcopy".to_string(),
            argv: vec!["-pboard".to_string(), "general".to_string()],
            drill: "a-drill".to_string(),
            line: "niwa.run(\"pbcopy -pboard general\")".to_string(),
        }];
        assert!(unaccounted(&shapes, &exempt).is_none());
        assert!(unaccounted(&shapes, &[]).is_some());
        let ledger = [asked("rustup", &["component", "list", "--installed"])];
        let shapes = folded(&ledger, &contracts(), "a-scenario", &[]);
        assert!(unaccounted(&shapes, &[]).is_none());
    }

    #[test]
    fn a_harvest_over_drills_that_all_passed_is_no_refusal() {
        assert!(short(&[], &[]).is_none());
    }

    #[test]
    fn a_drill_that_failed_is_named_and_so_is_one_that_said_nothing() {
        let refused = short(
            &["97-sample (exit 1)".to_string()],
            &["12-day-one".to_string()],
        )
        .unwrap_or_default();
        assert!(
            refused.contains("97-sample (exit 1) did not pass"),
            "{refused}"
        );
        assert!(refused.contains("12-day-one recorded no call"), "{refused}");
    }
}
