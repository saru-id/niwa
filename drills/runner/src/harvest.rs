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
/// waits eleven seconds on a slow install; five minutes is far past
/// any of them and short of a run that has wedged.
const DEADLINE: Duration = Duration::from_mins(5);

/// How often a running drill is asked whether it is done. A drill
/// costs seconds, so a twentieth of a second is under what anybody
/// notices and above the cost of one waitpid.
const POLL: Duration = Duration::from_millis(50);

/// One invocation shape, and where it came from.
struct Shape {
    tool: String,
    argv: Vec<String>,
    seen: usize,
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
        let calls = read(&trace);
        println!("  {named} · {} calls · exit {code}", calls.len());
        if code != 0 {
            failed.push(format!("{named} (exit {code})"));
        }
        if calls.is_empty() {
            silent.push(named.clone());
        }
        for call in calls {
            fold(&mut shapes, call, &named);
        }
    }
    for shape in &mut shapes {
        shape.entry = held_by(contracts, shape);
    }

    let unseen = never_seen(contracts, &shapes);
    if check {
        let exempt = crate::exempt::load(&Path::new(crate::REPO).join(crate::exempt::LIST))?;
        if let Some(refusal) = unaccounted(&shapes, &exempt) {
            return Err(refusal);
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

/// Every shape no contract holds and no exemption names, and every
/// exemption no drill produces any more.
///
/// The second half is what keeps the list honest as drills retire. An
/// exemption nothing reaches excuses nothing, and it would go on
/// standing between a real shape and this gate.
fn unaccounted(shapes: &[Shape], exempt: &[crate::exempt::Exempt]) -> Option<String> {
    let same = |held: &crate::exempt::Exempt, shape: &Shape| {
        held.tool == shape.tool && held.argv == shape.argv
    };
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
    if !stray.is_empty() {
        return Some(format!(
            "✗ harvesting the drills\n  \
             niwa asked for {}, and nothing holds {}\n  \
             give each one a contract entry, or write it into {} as an interior tool nothing inventories\n  \
             nothing outside the harvest machine was touched",
            stray.join(", "),
            if stray.len() == 1 { "it" } else { "them" },
            crate::exempt::LIST
        ));
    }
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
        format!(
            "✗ harvesting the drills\n  \
             {} names {}, and no drill asks for {} any more\n  \
             take the line out: the list shrinks as drills retire\n  \
             nothing outside the harvest machine was touched",
            crate::exempt::LIST,
            dead.join(", "),
            if dead.len() == 1 { "it" } else { "them" }
        )
    })
}

/// A drill that failed and a drill that recorded nothing are the two
/// ways a harvest can be short of the truth, and both are refusals: a
/// proposal built from half a run reads as a complete inventory.
fn short(failed: &[String], silent: &[String]) -> Option<String> {
    let mut refusals = Vec::new();
    if !failed.is_empty() {
        refusals.push(format!(
            "✗ harvesting the drills\n  \
             {} did not pass\n  \
             run that drill on its own and fix it, then harvest again\n  \
             the proposals were written; they stop where that drill stopped",
            failed.join(", ")
        ));
    }
    if !silent.is_empty() {
        refusals.push(format!(
            "✗ harvesting the drills\n  \
             {} recorded no call at all\n  \
             read the drill: interposition rests on NIWA_BIN surviving its own scrub\n  \
             the proposals were written; they are short by whatever that drill reaches",
            silent.join(", ")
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
fn read(trace: &Path) -> Vec<Traced> {
    std::fs::read_to_string(trace).map_or_else(
        |_| Vec::new(),
        |held| {
            held.lines()
                .filter_map(|line| serde_json::from_str(line).ok())
                .collect()
        },
    )
}

fn fold(shapes: &mut Vec<Shape>, call: Traced, drill: &str) {
    let argv: Vec<String> = call.argv.iter().map(|word| generalized(word)).collect();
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
fn generalized(word: &str) -> String {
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

/// Every tool a shape names, in the order the tools were first seen,
/// sorted so a re-run reads as a diff of the last one.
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
    format!(
        "✗ harvesting the drills\n  \
         {happened}\n  \
         fix that, then run drills harvest again\n  \
         nothing outside the harvest machine was touched"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sandbox_path_is_proposed_as_a_placeholder() {
        assert_eq!(generalized("/var/folders/ab/cd/T/tmp.9/home"), "{path}");
        assert_eq!(
            generalized("--prefix=/private/var/folders/ab/brew"),
            "--prefix={path}"
        );
    }

    #[test]
    fn every_other_word_is_left_for_a_person_to_judge() {
        assert_eq!(generalized("install"), "install");
        assert_eq!(generalized("gui/501/id.saru.niwa"), "gui/501/id.saru.niwa");
    }

    #[test]
    fn a_harvest_over_drills_that_all_passed_is_no_refusal() {
        assert!(short(&[], &[]).is_none());
    }

    #[test]
    fn a_drill_that_failed_is_named_and_so_is_one_that_said_nothing() {
        let refused = short(
            &["06-drift-pull (exit 1)".to_string()],
            &["12-day-one".to_string()],
        )
        .unwrap_or_default();
        assert!(
            refused.contains("06-drift-pull (exit 1) did not pass"),
            "{refused}"
        );
        assert!(refused.contains("12-day-one recorded no call"), "{refused}");
    }
}
