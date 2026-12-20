//! A contract file: every invocation niwa makes of one tool, and what
//! that tool answers.
//!
//! The contracts are everything a scenario's machine offers. Every
//! tool on the machine's PATH is a symlink to the shim, and the shim
//! answers from here, so an argv shape no contract holds is a failure
//! rather than a fall-through to the developer's own tools.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use mlua::Table;

use crate::inventory::{
    Answer, Behaving, Clause, Effect, Entry, Fixture, Forward, Inventory, Item, Kind, Knob,
    Predicate, Respond, Tool, Word,
};
use crate::luau;
use crate::scenario::Wound;

/// The facts every template may name, whatever the tool. `{home}` is
/// the machine's home directory, `{uid}` the user id that owns it,
/// `{brew_prefix}` the package prefix the machine's environment points
/// at, `{remotes}` the directory a hand step lays a repository in for
/// a forwarded git to reach as upstream, `{root}` the directory the
/// whole machine stands in, `{host}` the name the machine answers to,
/// and `{hardware}` its hardware id.
const MACHINE_FACTS: [&str; 7] = [
    "home",
    "uid",
    "brew_prefix",
    "remotes",
    "root",
    "host",
    "hardware",
];

/// The refusals a behavior can speak with. One name per behavior that
/// says anything, so a contract cannot carry words nothing reaches.
const REFUSALS: [&str; 3] = ["locked", "denied", "garbage"];

/// The compiled contracts, and the binary that answers from them.
pub struct Contracts {
    tools: Vec<Tool>,
    shim: PathBuf,
}

impl Contracts {
    /// Compile every contract file in the directory, in tool order.
    ///
    /// A broken contract stops the run here, once, rather than inside
    /// a scenario step where it would read as a tool failing.
    pub fn load(directory: &Path, shim: PathBuf) -> Result<Self, String> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(directory)
            .map_err(|error| format!("{} could not be read: {error}", directory.display()))?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|held| held == "luau"))
            .collect();
        files.sort();
        let mut tools = Vec::new();
        for file in &files {
            tools.push(compile(file)?);
        }
        // A relative shim is read against the directory the runner
        // started in. It is made whole here, once, so every machine
        // takes its own copy from the same file and a refusal names
        // that file in full.
        let shim = std::path::absolute(&shim).unwrap_or(shim);
        Ok(Self { tools, shim })
    }

    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    pub fn shim(&self) -> &Path {
        &self.shim
    }

    /// Every tool a machine plants a shim for. A file that names only
    /// knobs answers nothing and nothing links to it, so no command
    /// naming that word could ever be mistaken for a call niwa made.
    /// Both worlds read this one list, which is what makes a machine at
    /// the far end offer the tools a machine here offers.
    pub fn inventoried(&self) -> impl Iterator<Item = &str> {
        self.tools
            .iter()
            .filter(|tool| !tool.entries.is_empty())
            .map(|tool| tool.name.as_str())
    }

    /// Every inventoried tool niwa spawns itself, which is every one but
    /// the interior tools. A user command may not name one of these:
    /// the ledger could not tell that call from niwa's.
    pub fn spawned(&self) -> impl Iterator<Item = &str> {
        self.tools
            .iter()
            .filter(|tool| !tool.entries.is_empty() && !tool.interior)
            .map(|tool| tool.name.as_str())
    }

    /// Every tool a machine plants a shim for that a config asks for
    /// and niwa never spawns. A user command reaches one of these by
    /// its bare name and no other.
    pub fn interior(&self) -> impl Iterator<Item = &str> {
        self.tools
            .iter()
            .filter(|tool| !tool.entries.is_empty() && tool.interior)
            .map(|tool| tool.name.as_str())
    }

    /// Every environment variable a machine runs under, from the one
    /// contract file that names knobs instead of invocations.
    pub fn knobs(&self) -> impl Iterator<Item = &Knob> {
        self.tools.iter().flat_map(|tool| &tool.knobs)
    }

    /// Resolve a scenario's world against the contracts: which entries
    /// each binding covers, and whether the tool can say what the
    /// behavior needs it to say.
    pub fn behaviors(&self, wounds: &[Wound]) -> Result<Vec<Behaving>, String> {
        let mut behaviors = Vec::new();
        for wound in wounds {
            let Some(tool) = self.tools.iter().find(|held| held.name == wound.tool) else {
                return Err(format!(
                    "the world wounds {}, and drills/contracts holds no such tool",
                    wound.tool
                ));
            };
            let entries: Vec<String> =
                tool.entries
                    .iter()
                    .filter(|entry| {
                        wound.verb.as_ref().is_none_or(|asked| {
                            verb(entry).is_some_and(|held| same_verb(held, asked))
                        })
                    })
                    .map(|entry| entry.name.clone())
                    .collect();
            if entries.is_empty() {
                return Err(format!(
                    "the world wounds {} {}, and no entry of that tool starts with it",
                    wound.tool,
                    wound.verb.as_deref().unwrap_or("any")
                ));
            }
            if let Some(refusal) = wound.behavior.refusal()
                && !tool.refusals.contains_key(refusal)
            {
                return Err(format!(
                    "the world asks {} to {}, and its contract holds no {refusal} refusal",
                    wound.tool,
                    wound.behavior.spelled()
                ));
            }
            behaviors.push(Behaving {
                tool: wound.tool.clone(),
                entries,
                behavior: wound.behavior,
                step: wound.step,
            });
        }
        Ok(behaviors)
    }

    /// The compiled contracts, as the shim reads them off the machine.
    pub fn inventory(&self, behaviors: Vec<Behaving>) -> Result<String, String> {
        serde_json::to_string(&Inventory {
            tools: self.tools.clone(),
            behaviors,
        })
        .map_err(|error| format!("the inventory did not render: {error}"))
    }

    /// The control directory and one symlink per inventoried tool, each
    /// leading to `shim`, the machine's own copy of the shim.
    /// The name the symlink carries is what tells the shim which tool
    /// it was called as, so the link name and the contract's `tool`
    /// are the same word.
    pub fn plant(&self, root: &Path, shim: &Path) -> Result<(), String> {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::create_dir_all(root.join("drill"))
            .map_err(|error| format!("the control directory was not built: {error}"))?;
        for tool in self.inventoried() {
            let link = root.join("bin").join(tool);
            std::os::unix::fs::symlink(shim, &link)
                .map_err(|error| format!("{} was not linked: {error}", link.display()))?;
            // A link that leads to no program is passed over on PATH,
            // and the tool's name resolves to the real one behind it.
            let runs = std::fs::metadata(&link)
                .is_ok_and(|led| led.is_file() && led.permissions().mode() & 0o111 != 0);
            if !runs {
                return Err(format!(
                    "{} leads to {}, which is not an executable file",
                    link.display(),
                    shim.display()
                ));
            }
        }
        Ok(())
    }
}

/// The tool's own verb: the first literal word of an entry's shape.
/// This is what `on_install` in a scenario binds against.
fn verb(entry: &Entry) -> Option<&str> {
    entry.argv.iter().find_map(|word| match word {
        Word::Literal(text) => Some(text.as_str()),
        _ => None,
    })
}

/// `on_find_generic_password` binds `find-generic-password`. A word a
/// scenario writes is a Luau name, so the dashes arrive as
/// underscores and the two spellings are one verb.
fn same_verb(entry: &str, asked: &str) -> bool {
    entry.replace('-', "_") == asked.replace('-', "_")
}

fn compile(path: &Path) -> Result<Tool, String> {
    let id = path
        .file_stem()
        .map(|id| id.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{} is not a contract file", path.display()))?;
    let source =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    evaluate(&source, &id)
}

fn evaluate(source: &str, id: &str) -> Result<Tool, String> {
    let raised = |error: mlua::Error| format!("{id}.luau: {error}");
    let lua = luau::interpreter("contract").map_err(raised)?;
    let words = vocabulary(&lua).map_err(raised)?;
    let environment = luau::environment(&lua, words, "contract").map_err(raised)?;
    let header: Table = lua
        .load(source)
        .set_name(format!("@{id}.luau"))
        .set_environment(environment)
        .call(())
        .map_err(raised)?;
    read(&header, id)
}

/// The environment a contract file runs in. Each word returns the
/// plain table it was given, or the plain table it stands for; all
/// the checking is here in Rust, so the vocabulary stays something a
/// person reads in one screen.
pub fn vocabulary(lua: &mlua::Lua) -> mlua::Result<Table> {
    let words = lua.create_table()?;
    words.set(
        "contract",
        lua.create_function(|_, header: Table| Ok(header))?,
    )?;
    words.set("entry", lua.create_function(|_, entry: Table| Ok(entry))?)?;
    words.set("knob", lua.create_function(|_, knob: Table| Ok(knob))?)?;

    words.set(
        "fixture_holds",
        lua.create_function(|lua, (fixture, value): (String, String)| {
            let held = lua.create_table()?;
            held.set("kind", "fixture_holds")?;
            held.set("fixture", fixture)?;
            held.set("value", value)?;
            Ok(held)
        })?,
    )?;
    words.set(
        "laid",
        lua.create_function(|lua, path: String| {
            let held = lua.create_table()?;
            held.set("kind", "laid")?;
            held.set("path", path)?;
            Ok(held)
        })?,
    )?;
    let otherwise = lua.create_table()?;
    otherwise.set("kind", "otherwise")?;
    words.set("otherwise", otherwise)?;

    let fs = lua.create_table()?;
    fs.set(
        "write",
        lua.create_function(|lua, (path, content): (String, String)| {
            let effect = lua.create_table()?;
            effect.set("kind", "write")?;
            effect.set("path", path)?;
            effect.set("content", content)?;
            Ok(effect)
        })?,
    )?;
    fs.set(
        "remove",
        lua.create_function(|lua, path: String| {
            let effect = lua.create_table()?;
            effect.set("kind", "remove")?;
            effect.set("path", path)?;
            Ok(effect)
        })?,
    )?;
    words.set("fs", fs)?;
    Ok(words)
}

fn read(header: &Table, id: &str) -> Result<Tool, String> {
    luau::only(
        header,
        &crate::dialect::names(crate::dialect::CONTRACT),
        "the contract",
        id,
    )?;
    let name = luau::text(header, "tool", "the contract", id)?;
    if name != id {
        return Err(luau::broke(
            id,
            &format!("the contract is for \"{name}\" but the file is {id}.luau"),
        ));
    }
    let fixtures = fixtures_of(header, id)?;
    let facts = machine_facts(&fixtures);
    let refusals = refusals_of(header, &facts, id)?;
    let knobs = knobs_of(header, id)?;
    let forward = forward_of(header, &facts, id)?;
    let interior = header
        .get::<Option<bool>>("interior")
        .map_err(|error| luau::broke(id, &format!("interior: {error}")))?
        .unwrap_or(false);
    let entries = entries_of(header, &fixtures, &facts, interior, id)?;
    if forward.is_none()
        && let Some(entry) = entries
            .iter()
            .find(|entry| matches!(entry.answer, Answer::Forward))
    {
        return Err(luau::broke(
            id,
            &format!(
                "entry {} is forwarded, and the contract names no forward program",
                entry.name
            ),
        ));
    }
    Ok(Tool {
        name,
        fixtures,
        refusals,
        entries,
        knobs,
        forward,
        interior,
    })
}

/// The real program a tool's forwarded entries hand their calls to.
///
/// The program is an absolute path, so no PATH lookup can land on a
/// shim. Every value of its environment is a template, checked here
/// the way an answer is. git's environment keeps out the person's own
/// config and every transport but a local file. A hand step can still
/// add config of its own, so the environment binds what niwa asks and
/// not what a scenario file does.
fn forward_of(
    header: &Table,
    facts: &BTreeSet<String>,
    id: &str,
) -> Result<Option<Forward>, String> {
    let Some(held) = header
        .get::<Option<Table>>("forward")
        .map_err(|error| luau::broke(id, &format!("forward: {error}")))?
    else {
        return Ok(None);
    };
    luau::only(
        &held,
        &crate::dialect::names(crate::dialect::FORWARD),
        "the forward",
        id,
    )?;
    let program = luau::text(&held, "program", "the forward", id)?;
    if !Path::new(&program).is_absolute() {
        return Err(luau::broke(
            id,
            &format!("the forward runs \"{program}\", and it must be an absolute path"),
        ));
    }
    let listed: Table = held
        .get("env")
        .map_err(|error| luau::broke(id, &format!("the forward needs env: {error}")))?;
    let mut env = BTreeMap::new();
    for pair in listed.pairs::<String, mlua::Value>() {
        let (name, _) =
            pair.map_err(|error| luau::broke(id, &format!("the forward's env: {error}")))?;
        let value = template(&listed, &name, facts, "the forward's env", id)?;
        env.insert(name, value);
    }
    Ok(Some(Forward { program, env }))
}

/// The names a template may hold before any entry binds a word: the
/// machine's own facts, and every fixture the tool names. A fixture
/// that is one word stands for that word; a list stands for its words
/// one per line, which is the shape a tool that answers with a list
/// prints.
fn machine_facts(fixtures: &BTreeMap<String, Fixture>) -> BTreeSet<String> {
    let mut facts: BTreeSet<String> = MACHINE_FACTS.iter().map(ToString::to_string).collect();
    facts.extend(fixtures.keys().cloned());
    facts
}

fn fixtures_of(header: &Table, id: &str) -> Result<BTreeMap<String, Fixture>, String> {
    let mut fixtures = BTreeMap::new();
    let Some(listed) = header
        .get::<Option<Table>>("fixtures")
        .map_err(|error| luau::broke(id, &format!("fixtures: {error}")))?
    else {
        return Ok(fixtures);
    };
    for pair in listed.pairs::<String, mlua::Value>() {
        let (name, value) = pair.map_err(|error| luau::broke(id, &format!("fixtures: {error}")))?;
        let fixture = match value {
            mlua::Value::String(word) => Fixture::Word(word.to_string_lossy()),
            mlua::Value::Table(list) => {
                let mut held = Vec::new();
                for word in list.sequence_values::<String>() {
                    held.push(
                        word.map_err(|error| luau::broke(id, &format!("fixture {name}: {error}")))?,
                    );
                }
                Fixture::List(held)
            }
            _ => {
                return Err(luau::broke(
                    id,
                    &format!("fixture {name} is neither a word nor a list of words"),
                ));
            }
        };
        fixtures.insert(name, fixture);
    }
    Ok(fixtures)
}

fn refusals_of(
    header: &Table,
    facts: &BTreeSet<String>,
    id: &str,
) -> Result<BTreeMap<String, Respond>, String> {
    let mut refusals = BTreeMap::new();
    let Some(listed) = header
        .get::<Option<Table>>("refusals")
        .map_err(|error| luau::broke(id, &format!("refusals: {error}")))?
    else {
        return Ok(refusals);
    };
    for pair in listed.pairs::<String, Table>() {
        let (name, held) = pair.map_err(|error| luau::broke(id, &format!("refusals: {error}")))?;
        if !REFUSALS.contains(&name.as_str()) {
            return Err(luau::broke(
                id,
                &format!(
                    "refusal {name} answers no behavior; they are {}",
                    REFUSALS.join(", ")
                ),
            ));
        }
        // A refusal answers instead of the entry, so it never lays an
        // effect: a wounded tool that changed the machine would be
        // the scenario proving the opposite of what it declared.
        luau::only(
            &held,
            &crate::dialect::names(crate::dialect::REFUSAL),
            "a refusal",
            id,
        )?;
        refusals.insert(
            name.clone(),
            respond_of(&held, facts, &format!("refusal {name}"), id)?,
        );
    }
    Ok(refusals)
}

fn knobs_of(header: &Table, id: &str) -> Result<Vec<Knob>, String> {
    let mut knobs = Vec::new();
    let Some(listed) = header
        .get::<Option<Table>>("knobs")
        .map_err(|error| luau::broke(id, &format!("knobs: {error}")))?
    else {
        return Ok(knobs);
    };
    for knob in listed.sequence_values::<Table>() {
        let knob = knob.map_err(|error| luau::broke(id, &format!("a knob: {error}")))?;
        luau::only(
            &knob,
            &crate::dialect::names(crate::dialect::KNOB),
            "a knob",
            id,
        )?;
        let name = luau::text(&knob, "name", "a knob", id)?;
        let cite = cite_of(&luau::text(&knob, "cite", "a knob", id)?, &name, id)?;
        knobs.push(Knob {
            name,
            cite,
            value: knob
                .get::<Option<String>>("value")
                .map_err(|error| luau::broke(id, &format!("a knob: value: {error}")))?,
        });
    }
    Ok(knobs)
}

fn entries_of(
    header: &Table,
    fixtures: &BTreeMap<String, Fixture>,
    facts: &BTreeSet<String>,
    interior: bool,
    id: &str,
) -> Result<Vec<Entry>, String> {
    let mut entries: Vec<Entry> = Vec::new();
    let Some(listed) = header
        .get::<Option<Table>>("entries")
        .map_err(|error| luau::broke(id, &format!("entries: {error}")))?
    else {
        return Ok(entries);
    };
    for entry in listed.sequence_values::<Table>() {
        let entry = entry
            .map_err(|error| luau::broke(id, &format!("an entry is not an entry: {error}")))?;
        let entry = entry_of(&entry, fixtures, facts, interior, id)?;
        // A report points at one entry by its name, so two entries
        // sharing one name leave a refusal naming a line that could
        // be either of them.
        if let Some(held) = entries.iter().find(|held| held.name == entry.name) {
            return Err(luau::broke(
                id,
                &format!(
                    "two entries are named {}: `{}` and `{}`",
                    entry.name,
                    spelled(held),
                    spelled(&entry)
                ),
            ));
        }
        entries.push(entry);
    }
    Ok(entries)
}

/// The shape as a contract file spells it, for a report that has to
/// point at one entry.
pub fn spelled(entry: &Entry) -> String {
    entry
        .argv
        .iter()
        .map(|word| match word {
            Word::Literal(text) => text.clone(),
            Word::One { label, .. } => format!("{{{label}}}"),
            Word::Rest { label, .. } => format!("{{{label}...}}"),
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// The context one entry's answer is read against: the tool's
/// fixtures, the facts a template may name, the entry's own name for a
/// report, and the file the reading belongs to. It rides by reference
/// through the answer chain rather than as four arguments each hop.
#[derive(Clone, Copy)]
struct Reading<'a> {
    fixtures: &'a BTreeMap<String, Fixture>,
    facts: &'a BTreeSet<String>,
    name: &'a str,
    id: &'a str,
}

fn entry_of(
    entry: &Table,
    fixtures: &BTreeMap<String, Fixture>,
    facts: &BTreeSet<String>,
    interior: bool,
    id: &str,
) -> Result<Entry, String> {
    luau::only(
        entry,
        &crate::dialect::names(crate::dialect::ENTRY),
        "an entry",
        id,
    )?;
    let name = luau::text(entry, "name", "an entry", id)?;
    let cite = cite_of(&luau::text(entry, "cite", "an entry", id)?, &name, id)?;
    configured(&cite, interior, &name, id)?;
    let kinds = kinds_of(entry, &name, id)?;
    let listed: Table = entry
        .get("argv")
        .map_err(|error| luau::broke(id, &format!("entry {name} needs argv: {error}")))?;
    let mut spelled = Vec::new();
    for word in listed.sequence_values::<String>() {
        spelled.push(
            word.map_err(|error| luau::broke(id, &format!("entry {name}: argv holds {error}")))?,
        );
    }
    let argv = argv_of(&spelled, &kinds, &name, id)?;
    for label in kinds.keys() {
        if !argv.iter().any(|word| bound(word) == Some(label.as_str())) {
            return Err(luau::broke(
                id,
                &format!("entry {name} types {label}, and its argv binds no such word"),
            ));
        }
    }
    // A word that bound one word can be named in a template; a word
    // that bound the rest cannot, because there is no one word to
    // stand for it.
    let mut facts = facts.clone();
    for word in &argv {
        if let Word::One { label, .. } = word {
            facts.insert(label.clone());
        }
    }
    let answer = answer_of(
        entry,
        &Reading {
            fixtures,
            facts: &facts,
            name: &name,
            id,
        },
    )?;
    Ok(Entry {
        name,
        cite,
        argv,
        answer,
    })
}

fn answer_of(entry: &Table, reading: &Reading) -> Result<Answer, String> {
    let Reading { name, id, .. } = *reading;
    let each = entry
        .get::<Option<String>>("each")
        .map_err(|error| luau::broke(id, &format!("entry {name}: each: {error}")))?;
    let responds = entry
        .get::<Option<Table>>("respond")
        .map_err(|error| luau::broke(id, &format!("entry {name}: respond: {error}")))?;
    let forwarded = entry
        .get::<Option<bool>>("forwarded")
        .map_err(|error| luau::broke(id, &format!("entry {name}: forwarded: {error}")))?
        .unwrap_or(false);
    if forwarded {
        if each.is_some() || responds.is_some() {
            return Err(luau::broke(
                id,
                &format!("entry {name} is forwarded and answers too; it does one or the other"),
            ));
        }
        return Ok(Answer::Forward);
    }
    match (each, responds) {
        (Some(_), Some(_)) => Err(luau::broke(
            id,
            &format!("entry {name} both responds and answers per item; it does one or the other"),
        )),
        (None, Some(table)) => {
            let splits = entry
                .contains_key("split")
                .map_err(|error| luau::broke(id, &format!("entry {name}: split: {error}")))?;
            if splits {
                return Err(luau::broke(
                    id,
                    &format!("entry {name} splits, and only an entry answering per item does"),
                ));
            }
            says_of(&table, reading)
        }
        (Some(label), None) => each_of(entry, &label, reading),
        (None, None) => Err(luau::broke(
            id,
            &format!("entry {name} needs respond, or each and item, or forwarded"),
        )),
    }
}

/// `respond = { exit = 0 }` is one answer; a list of clauses is an
/// answer per condition, and the first whose condition holds wins.
/// Either shape may lay an effect: `brew services start` writes the
/// plist its own check reads back, and the invocation is not batched.
fn says_of(table: &Table, reading: &Reading) -> Result<Answer, String> {
    let Reading {
        facts, name, id, ..
    } = *reading;
    if table.raw_len() == 0 {
        luau::only(
            table,
            &crate::dialect::names(crate::dialect::RESPOND),
            "an answer",
            id,
        )?;
        return Ok(Answer::Says(vec![Clause {
            when: Predicate::Otherwise,
            respond: respond_of(table, facts, &format!("entry {name}"), id)?,
            effect: effects_of(table, reading)?,
        }]));
    }
    let mut clauses = Vec::new();
    for clause in table.sequence_values::<Table>() {
        let clause =
            clause.map_err(|error| luau::broke(id, &format!("entry {name}: respond: {error}")))?;
        luau::only(
            &clause,
            &crate::dialect::names(crate::dialect::RESPOND_CLAUSE),
            "a clause",
            id,
        )?;
        clauses.push(Clause {
            when: predicate_of(&clause, reading)?,
            respond: respond_of(&clause, facts, &format!("entry {name}"), id)?,
            effect: effects_of(&clause, reading)?,
        });
    }
    ends_open(clauses.iter().map(|clause| &clause.when), name, id)?;
    Ok(Answer::Says(clauses))
}

fn each_of(entry: &Table, label: &str, reading: &Reading) -> Result<Answer, String> {
    let Reading { name, id, .. } = *reading;
    let listed: Table = entry
        .get("item")
        .map_err(|error| luau::broke(id, &format!("entry {name} needs item: {error}")))?;
    let split = entry
        .get::<Option<String>>("split")
        .map_err(|error| luau::broke(id, &format!("entry {name}: split: {error}")))?;
    if split.as_ref().is_some_and(String::is_empty) {
        return Err(luau::broke(
            id,
            &format!("entry {name} splits on nothing, and a separator is at least one character"),
        ));
    }
    // Inside an item clause the word being answered about is `{item}`.
    // An entry that splits answers about two halves of it, and the
    // second is `{item_tail}`.
    let mut facts = reading.facts.clone();
    facts.insert("item".to_string());
    if split.is_some() {
        facts.insert("item_tail".to_string());
    }
    let reading = Reading {
        facts: &facts,
        ..*reading
    };
    let mut clauses = Vec::new();
    for clause in listed.sequence_values::<Table>() {
        let clause =
            clause.map_err(|error| luau::broke(id, &format!("entry {name}: item: {error}")))?;
        luau::only(
            &clause,
            &crate::dialect::names(crate::dialect::ITEM_CLAUSE),
            "an item clause",
            id,
        )?;
        clauses.push(Item {
            when: predicate_of(&clause, &reading)?,
            failed: clause
                .get::<Option<bool>>("failed")
                .map_err(|error| luau::broke(id, &format!("entry {name}: failed: {error}")))?
                .unwrap_or(false),
            stderr: template(&clause, "stderr", &facts, &format!("entry {name}"), id)?,
            effect: effects_of(&clause, &reading)?,
        });
    }
    ends_open(clauses.iter().map(|clause| &clause.when), name, id)?;
    let exit: Table = entry
        .get("exit")
        .map_err(|error| luau::broke(id, &format!("entry {name} needs exit: {error}")))?;
    luau::only(&exit, &["ok", "any_failed"], "an exit", id)?;
    Ok(Answer::Each {
        label: label.to_string(),
        split,
        clauses,
        ok: code_of(&exit, "ok", name, id)?,
        any_failed: code_of(&exit, "any_failed", name, id)?,
    })
}

/// Every list of conditions ends with `otherwise`. Without it an
/// invocation can fall off the end and be answered by nothing at all.
fn ends_open<'a>(
    conditions: impl Iterator<Item = &'a Predicate>,
    name: &str,
    id: &str,
) -> Result<(), String> {
    match conditions.last() {
        Some(Predicate::Otherwise) => Ok(()),
        _ => Err(luau::broke(
            id,
            &format!("entry {name}: the last condition is `otherwise`, so nothing falls through"),
        )),
    }
}

fn predicate_of(clause: &Table, reading: &Reading) -> Result<Predicate, String> {
    let Reading {
        fixtures,
        facts,
        name,
        id,
    } = *reading;
    let held: Table = clause
        .get("when")
        .map_err(|error| luau::broke(id, &format!("entry {name}: a clause needs when: {error}")))?;
    let kind = luau::text(&held, "kind", "a condition", id)?;
    match kind.as_str() {
        "otherwise" => Ok(Predicate::Otherwise),
        "fixture_holds" => {
            let fixture = luau::text(&held, "fixture", "a condition", id)?;
            if !matches!(fixtures.get(&fixture), Some(Fixture::List(_))) {
                return Err(luau::broke(
                    id,
                    &format!(
                        "entry {name} asks whether fixture {fixture} holds a word, and that fixture is no list"
                    ),
                ));
            }
            Ok(Predicate::FixtureHolds {
                fixture,
                value: template(&held, "value", facts, &format!("entry {name}"), id)?,
            })
        }
        "laid" => Ok(Predicate::Laid {
            path: template(&held, "path", facts, &format!("entry {name}"), id)?,
        }),
        other => Err(luau::broke(
            id,
            &format!("entry {name}: {other} is no condition"),
        )),
    }
}

fn effects_of(clause: &Table, reading: &Reading) -> Result<Vec<Effect>, String> {
    let Reading {
        facts, name, id, ..
    } = *reading;
    let mut effects = Vec::new();
    let Some(listed) = clause
        .get::<Option<Table>>("effect")
        .map_err(|error| luau::broke(id, &format!("entry {name}: effect: {error}")))?
    else {
        return Ok(effects);
    };
    for effect in listed.sequence_values::<Table>() {
        let effect =
            effect.map_err(|error| luau::broke(id, &format!("entry {name}: effect: {error}")))?;
        let kind = luau::text(&effect, "kind", "an effect", id)?;
        let whose = format!("entry {name}");
        let path = template(&effect, "path", facts, &whose, id)?;
        effects.push(match kind.as_str() {
            "write" => Effect::Write {
                path,
                content: template(&effect, "content", facts, &whose, id)?,
            },
            "remove" => Effect::Remove { path },
            other => {
                return Err(luau::broke(
                    id,
                    &format!("entry {name}: {other} is no effect"),
                ));
            }
        });
    }
    Ok(effects)
}

/// The label a word binds, when it binds one.
fn bound(word: &Word) -> Option<&str> {
    match word {
        Word::Literal(_) => None,
        Word::One { label, .. } | Word::Rest { label, .. } => Some(label),
    }
}

/// `types = { formulae = "name" }`. A label with no entry here binds
/// any one word.
fn kinds_of(entry: &Table, name: &str, id: &str) -> Result<BTreeMap<String, Kind>, String> {
    let mut kinds = BTreeMap::new();
    let Some(listed) = entry
        .get::<Option<Table>>("types")
        .map_err(|error| luau::broke(id, &format!("entry {name}: types: {error}")))?
    else {
        return Ok(kinds);
    };
    for pair in listed.pairs::<String, String>() {
        let (label, spelled) =
            pair.map_err(|error| luau::broke(id, &format!("entry {name}: types: {error}")))?;
        let kind = match spelled.as_str() {
            "any" => Kind::Any,
            "name" => Kind::Name,
            other => {
                return Err(luau::broke(
                    id,
                    &format!(
                        "entry {name} types {label} as \"{other}\", and the kinds are any and name"
                    ),
                ));
            }
        };
        kinds.insert(label, kind);
    }
    Ok(kinds)
}

/// `{label}` binds one word, `{label...}` binds the rest and is legal
/// only last. A brace anywhere else is refused rather than half-read:
/// no invocation niwa makes carries one, so there is no escape for it.
fn argv_of(
    spelled: &[String],
    kinds: &BTreeMap<String, Kind>,
    name: &str,
    id: &str,
) -> Result<Vec<Word>, String> {
    let mut argv = Vec::new();
    for (at, word) in spelled.iter().enumerate() {
        let last = at + 1 == spelled.len();
        let Some(label) = word
            .strip_prefix('{')
            .and_then(|held| held.strip_suffix('}'))
        else {
            if word.contains(['{', '}']) {
                return Err(luau::broke(
                    id,
                    &format!("entry {name}: \"{word}\" is neither a literal nor a placeholder"),
                ));
            }
            argv.push(Word::Literal(word.clone()));
            continue;
        };
        let rest = label.ends_with("...");
        let label = label.trim_end_matches("...").to_string();
        if label.is_empty() {
            return Err(luau::broke(
                id,
                &format!("entry {name}: a placeholder needs a label"),
            ));
        }
        let kind = kinds.get(&label).copied().unwrap_or(Kind::Any);
        if rest && !last {
            return Err(luau::broke(
                id,
                &format!("entry {name}: {{{label}...}} binds the rest and must come last"),
            ));
        }
        argv.push(if rest {
            Word::Rest { label, kind }
        } else {
            Word::One { label, kind }
        });
    }
    Ok(argv)
}

/// `path:symbol`, and both halves present. The unit test below holds
/// the halves to a file that exists and a symbol that is in it; this
/// only refuses a shape no test could resolve.
///
/// The path is written from the repository root with no `.`, `..` or
/// empty part. `configured` judges a cite by how its path begins, and
/// `./tests/fixtures/…` names a config file without beginning the way
/// one does.
fn cite_of(cite: &str, name: &str, id: &str) -> Result<String, String> {
    let Some((path, symbol)) = cite
        .split_once(':')
        .filter(|(path, symbol)| !path.is_empty() && !symbol.is_empty())
    else {
        return Err(luau::broke(
            id,
            &format!("entry {name} cites \"{cite}\", and a cite is path:symbol"),
        ));
    };
    if path
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(luau::broke(
            id,
            &format!(
                "entry {name} cites \"{cite}\", and a cite's path is written from the repository root with no `.`, `..` or empty part"
            ),
        ));
    }
    Ok(format!("{path}:{symbol}"))
}

/// An interior tool is one a config asked for, so its entries cite
/// the config line that reaches it, by number. Every other tool is
/// one niwa or its installer spawns, so its entries cite that code
/// and never a config, nor any other file a config tree carries: a
/// config line is no evidence of what niwa does.
///
/// The disks the drills run on ignore case, so `Tests/fixtures/…` and
/// `….LUAU` name the same files, and both are compared without regard
/// to case.
fn configured(cite: &str, interior: bool, name: &str, id: &str) -> Result<(), String> {
    let (path, symbol) = cite.split_once(':').unwrap_or_default();
    let config = std::path::Path::new(path)
        .extension()
        .is_some_and(|held| held.eq_ignore_ascii_case("luau"));
    let fixtures = crate::scenario::FIXTURES;
    let fixture = path
        .get(..fixtures.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(fixtures));
    if interior && !(config && symbol.parse::<usize>().is_ok()) {
        return Err(luau::broke(
            id,
            &format!(
                "entry {name} cites \"{cite}\", and an interior entry cites the config line that reaches it, as path.luau:line"
            ),
        ));
    }
    if !interior && (config || fixture) {
        return Err(luau::broke(
            id,
            &format!(
                "entry {name} cites \"{cite}\", which is part of a config, and only an interior tool is reached from a config"
            ),
        ));
    }
    Ok(())
}

fn respond_of(
    table: &Table,
    facts: &BTreeSet<String>,
    whose: &str,
    id: &str,
) -> Result<Respond, String> {
    Ok(Respond {
        exit: code_of(table, "exit", whose, id)?,
        stdout: template(table, "stdout", facts, whose, id)?,
        stderr: template(table, "stderr", facts, whose, id)?,
    })
}

/// An exit code, defaulting to zero. A process exit code is one byte;
/// a contract naming anything else would be truncated by the
/// operating system instead.
fn code_of(table: &Table, key: &str, whose: &str, id: &str) -> Result<u8, String> {
    let spelled = table
        .get::<Option<i64>>(key)
        .map_err(|error| luau::broke(id, &format!("{whose}: {key}: {error}")))?
        .unwrap_or(0);
    u8::try_from(spelled).map_err(|_| {
        luau::broke(
            id,
            &format!("{whose} exits {spelled}, and an exit code is 0 to 255"),
        )
    })
}

/// One piece of text a machine's own facts are written into, checked
/// here so a misspelled fact is a red gate and not a literal brace in
/// a receipt.
fn template(
    table: &Table,
    key: &str,
    facts: &BTreeSet<String>,
    whose: &str,
    id: &str,
) -> Result<String, String> {
    let text = table
        .get::<Option<String>>(key)
        .map(Option::unwrap_or_default)
        .map_err(|error| luau::broke(id, &format!("{whose}: {key}: {error}")))?;
    for token in tokens(&text) {
        if !facts.contains(&token) {
            return Err(luau::broke(
                id,
                &format!("{whose}: {key} names {{{token}}}, and nothing here is called that"),
            ));
        }
    }
    Ok(text)
}

/// The facts a piece of text names. A brace pair holding anything but
/// a plain lower-case word is text and not a name: a receipt's own
/// JSON carries braces, and no fact is spelled that way.
fn tokens(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('}') else {
            break;
        };
        let word = &rest[..close];
        if crate::inventory::names_a_fact(word) {
            found.push(word.to_string());
        }
        rest = &rest[close + 1..];
    }
    found
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;
    use crate::inventory::Behavior;

    /// The repository root, as `main.rs` fixes it.
    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    fn refusal(source: &str) -> String {
        evaluate(source, "brew").err().unwrap()
    }

    fn header(body: &str) -> String {
        format!("return contract {{\n\ttool = \"brew\",\n{body}\n}}\n")
    }

    /// Freeze: every entry and every knob the drills ship is named and
    /// cited, and every cite resolves to a symbol still in the file it
    /// names. Without this the inventory drifts from niwa in silence.
    #[test]
    fn every_cite_resolves() {
        let root = Path::new(REPO);
        let contracts = Contracts::load(&root.join("drills/contracts"), PathBuf::new()).unwrap();
        assert!(!contracts.tools.is_empty());
        let mut cites: Vec<(&str, &str, &str)> = Vec::new();
        for tool in &contracts.tools {
            for entry in &tool.entries {
                assert!(
                    !entry.name.starts_with("TODO"),
                    "{}: entry {} is still a proposal",
                    tool.name,
                    entry.name
                );
                cites.push((&tool.name, &entry.name, &entry.cite));
            }
            for knob in &tool.knobs {
                cites.push((&tool.name, &knob.name, &knob.cite));
            }
        }
        for (tool, named, cite) in cites {
            let (path, symbol) = cite.split_once(':').unwrap();
            let source = std::fs::read_to_string(root.join(path))
                .unwrap_or_else(|_| panic!("{tool}: {named} names no file"));
            assert!(
                resolves(&source, tool, symbol),
                "{tool}: {named} cites {cite}, and nothing there names it"
            );
        }
    }

    /// An interior entry names the config line that reaches it, and
    /// any other entry names niwa's code. Each cite is held to its own
    /// kind when the file is read.
    #[test]
    fn an_interior_entry_cites_a_config_line_and_no_other_does() {
        let entry = |cite: &str| {
            format!(
                "\tentries = {{ entry {{ name = \"x\", cite = \"{cite}\", argv = {{}}, respond = {{ exit = 0 }} }} }},"
            )
        };
        let interior = |cite: &str| header(&format!("\tinterior = true,\n{}", entry(cite)));
        assert!(
            refusal(&interior("src/brew.rs:install"))
                .contains("an interior entry cites the config line that reaches it")
        );
        assert!(
            refusal(&interior("tests/fixtures/example/modules/dev.luau:run"))
                .contains("as path.luau:line")
        );
        assert!(
            evaluate(
                &interior("tests/fixtures/example/modules/dev.luau:20"),
                "brew"
            )
            .is_ok()
        );
        assert!(
            refusal(&header(&entry(
                "tests/fixtures/example/modules/dev.luau:20"
            )))
            .contains("only an interior tool is reached from a config")
        );
        assert!(
            refusal(&header(&entry("tests/fixtures/example/niwa.lock:15")))
                .contains("only an interior tool is reached from a config")
        );
        // The disks the drills run on ignore case, so a cite spelled in
        // another case names the same config file.
        for cite in [
            "Tests/fixtures/example/niwa.lock:15",
            "tests/Fixtures/example/niwa.lock:15",
            "tests/Fixtures/example/modules/dev.LUAU:20",
            "src/modules/dev.LUAU:20",
        ] {
            assert!(
                refusal(&header(&entry(cite)))
                    .contains("only an interior tool is reached from a config"),
                "{cite}"
            );
        }
    }

    /// A shim named by a relative path is made whole when the
    /// contracts load, and still plants links that resolve.
    #[test]
    fn a_relative_shim_plants_links_that_resolve() {
        let here = std::env::current_dir().unwrap();
        // The built shim, reached from the directory the test runs in
        // by climbing to the root, so the path is relative and still
        // leads to a program wherever the workspace was built.
        let shim = crate::probe::tests::shim();
        let relative: PathBuf = here
            .components()
            .skip(1)
            .map(|_| Path::new(".."))
            .collect::<PathBuf>()
            .join(shim.strip_prefix("/").unwrap());
        let contracts =
            Contracts::load(&Path::new(REPO).join("drills/contracts"), relative.clone()).unwrap();
        assert_eq!(contracts.shim(), here.join(relative));
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("bin")).unwrap();
        contracts.plant(root.path(), contracts.shim()).unwrap();
        let led = std::fs::read_link(root.path().join("bin/git")).unwrap();
        assert_eq!(led, contracts.shim());
    }

    /// A cite's path is judged by how it begins, so a path that is not
    /// already normal could name a config without beginning like one.
    #[test]
    fn a_cite_path_that_is_not_normal_is_refused() {
        let entry = |cite: &str| {
            header(&format!(
                "\tentries = {{ entry {{ name = \"x\", cite = \"{cite}\", argv = {{}}, respond = {{ exit = 0 }} }} }},"
            ))
        };
        for cite in [
            "./tests/fixtures/example/niwa.lock:15",
            "src/../tests/fixtures/example/niwa.lock:15",
            "src//brew.rs:install",
            "src/./brew.rs:install",
            "/src/brew.rs:install",
        ] {
            assert!(
                refusal(&entry(cite)).contains("no `.`, `..` or empty part"),
                "{cite}"
            );
        }
        assert!(evaluate(&entry("src/brew.rs:install"), "brew").is_ok());
    }

    /// Does this cite still point at the code that makes the call?
    ///
    /// A cite into Rust names a symbol, and a symbol is a word in the
    /// file. A shell script has no symbols, so a cite into one names a
    /// line, and what it has to point at is a line that runs the tool.
    /// A line that moved takes its number with it, which is the whole
    /// reason this is a gate.
    fn resolves(source: &str, tool: &str, symbol: &str) -> bool {
        let Ok(line) = symbol.parse::<usize>() else {
            return source.contains(symbol);
        };
        line.checked_sub(1)
            .and_then(|at| source.lines().nth(at))
            .is_some_and(|held| held.contains(tool))
    }

    fn shipped() -> Contracts {
        Contracts::load(&Path::new(REPO).join("drills/contracts"), PathBuf::new()).unwrap()
    }

    fn wound(tool: &str, verb: Option<&str>, behavior: Behavior) -> String {
        shipped()
            .behaviors(&[Wound {
                tool: tool.to_string(),
                verb: verb.map(ToString::to_string),
                behavior,
                step: 1,
            }])
            .err()
            .unwrap()
    }

    #[test]
    fn a_world_may_only_wound_a_tool_the_contracts_hold() {
        let refused = wound("brue", Some("install"), Behavior::HoldLock);
        assert!(
            refused.contains("drills/contracts holds no such tool"),
            "{refused}"
        );
    }

    #[test]
    fn a_verb_no_entry_starts_with_is_refused() {
        let refused = wound("brew", Some("tap"), Behavior::HoldLock);
        assert!(
            refused.contains("no entry of that tool starts with it"),
            "{refused}"
        );
    }

    /// A behavior speaks in the tool's own words, so a tool with no
    /// words for it cannot be asked to do it.
    #[test]
    fn a_behavior_a_tool_has_no_words_for_is_refused() {
        let refused = wound(
            "security",
            Some("find-generic-password"),
            Behavior::HoldLock,
        );
        assert!(refused.contains("holds no locked refusal"), "{refused}");
    }

    /// The verb is a Luau name in a scenario and a dashed word in a
    /// contract, and the two spellings are one verb.
    #[test]
    fn a_verb_reads_the_same_with_dashes_and_underscores() {
        let bound = shipped()
            .behaviors(&[Wound {
                tool: "security".to_string(),
                verb: Some("find_generic_password".to_string()),
                behavior: Behavior::Deny,
                step: 2,
            }])
            .unwrap();
        assert_eq!(bound[0].entries, ["keychain-has", "keychain-read"]);
    }

    #[test]
    fn a_whole_contract_reads_into_entries() {
        let source = header(
            "\tentries = {\n\
             \t\tentry {\n\
             \t\t\tname = \"outdated-quiet\",\n\
             \t\t\tcite = \"src/upstream.rs:outdated_counts\",\n\
             \t\t\targv = { \"outdated\", \"--quiet\" },\n\
             \t\t\trespond = { exit = 0, stdout = \"\" },\n\
             \t\t},\n\
             \t},",
        );
        let tool = evaluate(&source, "brew").unwrap();
        assert_eq!(tool.name, "brew");
        assert_eq!(tool.entries.len(), 1);
        assert_eq!(spelled(&tool.entries[0]), "outdated --quiet");
        let Answer::Says(clauses) = &tool.entries[0].answer else {
            panic!("the entry answers with one clause");
        };
        assert_eq!(clauses.len(), 1);
        assert_eq!(clauses[0].respond.exit, 0);
    }

    #[test]
    fn an_unknown_word_names_itself() {
        let source = header("\tentries = { entrie {} },");
        assert!(
            refusal(&source).contains("unknown contract word: entrie"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn the_tool_must_be_the_file_stem() {
        let refused = evaluate(&header("\tentries = {},"), "npm").err().unwrap();
        assert!(
            refused.contains("the contract is for \"brew\" but the file is npm.luau"),
            "{refused}"
        );
    }

    #[test]
    fn a_cite_that_is_not_path_and_symbol_is_refused() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"TODO\", argv = {}, respond = { exit = 0 },\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("cites \"TODO\", and a cite is path:symbol"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_exit_code_outside_one_byte_is_refused() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/brew.rs:install\", argv = {},\n\
             \t\trespond = { exit = 300 },\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("exits 300, and an exit code is 0 to 255"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn two_entries_may_not_share_one_name() {
        let source = header(
            "\tentries = {\n\
             \t\tentry { name = \"x\", cite = \"src/brew.rs:install\",\n\
             \t\t\targv = { \"install\" }, respond = { exit = 0 } },\n\
             \t\tentry { name = \"x\", cite = \"src/brew.rs:uninstall\",\n\
             \t\t\targv = { \"uninstall\" }, respond = { exit = 0 } },\n\
             \t},",
        );
        assert!(
            refusal(&source).contains("two entries are named x: `install` and `uninstall`"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_unknown_entry_key_names_itself() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/brew.rs:install\", argv = {},\n\
             \t\trespond = { exit = 0 }, flavor = {},\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("unknown key in an entry: flavor"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_template_naming_no_fact_is_refused() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/brew.rs:install\", argv = { \"install\" },\n\
             \t\trespond = { exit = 0, stdout = \"{verison}\" },\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("stdout names {verison}"),
            "{}",
            refusal(&source)
        );
    }

    /// A receipt is JSON, and JSON is braces. Only a plain lower-case
    /// word between braces is a fact.
    #[test]
    fn a_brace_that_is_not_a_fact_is_text() {
        assert_eq!(
            tokens("{\"installed_on_request\":true}"),
            Vec::<String>::new()
        );
        assert_eq!(
            tokens("{brew_prefix}/Cellar/{item}/{version}/x"),
            ["brew_prefix", "item", "version"]
        );
    }

    #[test]
    fn a_list_of_clauses_ends_with_otherwise() {
        let source = header(
            "\tfixtures = { held = { \"one\" } },\n\
             \tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/brew.rs:install\", argv = { \"info\", \"{name}\" },\n\
             \t\trespond = {\n\
             \t\t\t{ when = fixture_holds(\"held\", \"{name}\"), exit = 0 },\n\
             \t\t},\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("the last condition is `otherwise`"),
            "{}",
            refusal(&source)
        );
    }

    /// A marker's path is a template like an answer's, so a fact
    /// nothing holds is refused when the contract loads.
    #[test]
    fn a_marker_path_names_only_facts_the_machine_holds() {
        let laid = |path: &str| {
            header(&format!(
                "\tentries = {{ entry {{\n\
                 \t\tname = \"x\", cite = \"src/brew.rs:install\", argv = {{ \"info\" }},\n\
                 \t\trespond = {{\n\
                 \t\t\t{{ when = laid(\"{path}\"), exit = 1 }},\n\
                 \t\t\t{{ when = otherwise, exit = 0 }},\n\
                 \t\t}},\n\
                 \t}} }},"
            ))
        };
        let tool = evaluate(&laid("{home}/.marker"), "brew").unwrap();
        let Answer::Says(clauses) = &tool.entries[0].answer else {
            panic!("the entry answers with clauses");
        };
        assert!(matches!(&clauses[0].when, Predicate::Laid { path } if path == "{home}/.marker"));
        assert!(
            refusal(&laid("{hmoe}/.marker")).contains("names {hmoe}"),
            "{}",
            refusal(&laid("{hmoe}/.marker"))
        );
    }

    /// An invocation that is not batched still changes the machine:
    /// `brew services start` writes the plist its own check reads.
    #[test]
    fn a_whole_invocation_may_lay_an_effect() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/services.rs:brew_service_start\",\n\
             \t\targv = { \"services\", \"stop\", \"{formula}\" },\n\
             \t\trespond = { exit = 0, effect = { fs.remove(\"{home}/{formula}.plist\") } },\n\
             \t} },",
        );
        let tool = evaluate(&source, "brew").unwrap();
        let Answer::Says(clauses) = &tool.entries[0].answer else {
            panic!("the entry answers with one clause");
        };
        let [Effect::Remove { path }] = clauses[0].effect.as_slice() else {
            panic!("the clause takes the plist off the machine");
        };
        assert_eq!(path, "{home}/{formula}.plist");
    }

    /// A wounded tool answers instead of the entry, so a refusal that
    /// laid an effect would be a scenario proving the opposite of what
    /// it declared.
    #[test]
    fn a_refusal_that_names_an_effect_is_refused() {
        let source = header(
            "\trefusals = { locked = { exit = 1, effect = {} } },\n\
             \tentries = {},",
        );
        assert!(
            refusal(&source).contains("unknown key in a refusal: effect"),
            "{}",
            refusal(&source)
        );
    }

    /// The separator cuts a word the entry answers about, so an entry
    /// answering for the whole invocation has nothing to cut.
    #[test]
    fn an_entry_that_does_not_answer_per_item_may_not_split() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/mise.rs:install\", argv = { \"latest\", \"{request}\" },\n\
             \t\tsplit = \"@\", respond = { exit = 0 },\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("splits, and only an entry answering per item does"),
            "{}",
            refusal(&source)
        );
    }

    /// `{item_tail}` is what the separator cut off, so an entry with
    /// no separator names nothing by that word.
    #[test]
    fn the_tail_of_an_item_needs_a_separator_to_exist() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/mise.rs:install\",\n\
             \t\targv = { \"use\", \"--global\", \"{requests...}\" },\n\
             \t\teach = \"requests\",\n\
             \t\titem = { { when = otherwise, stderr = \"{item_tail}\" } },\n\
             \t\texit = { ok = 0, any_failed = 1 },\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("stderr names {item_tail}"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_entry_answers_one_way_or_the_other() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/brew.rs:install\", argv = { \"install\" },\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("needs respond, or each and item"),
            "{}",
            refusal(&source)
        );
    }

    /// A forwarded entry hands its call to the tool's own program, so a
    /// contract naming none has nowhere to send it.
    #[test]
    fn a_forwarded_entry_needs_a_forward_program() {
        let source = header(
            "\tentries = { entry {\n\
             \t\tname = \"x\", cite = \"src/brew.rs:install\", argv = { \"install\" },\n\
             \t\tforwarded = true,\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("names no forward program"),
            "{}",
            refusal(&source)
        );
    }

    /// The forward program is reached by absolute path, and its
    /// environment is a template like any answer.
    #[test]
    fn a_forward_runs_an_absolute_path_and_names_real_facts() {
        let relative = header("\tforward = { program = \"git\", env = {} },");
        assert!(
            refusal(&relative).contains("must be an absolute path"),
            "{}",
            refusal(&relative)
        );
        let misspelled =
            header("\tforward = { program = \"/usr/bin/git\", env = { X = \"{remote}\" } },");
        assert!(
            refusal(&misspelled).contains("names {remote}"),
            "{}",
            refusal(&misspelled)
        );
    }

    /// How long one local git command in these tests may take. Each
    /// touches a few files in a temporary directory and reaches no
    /// network, so ten seconds is far past what it needs.
    const GIT: std::time::Duration = std::time::Duration::from_secs(10);

    /// git, run the way a forwarded call runs it: the git contract's
    /// environment, with this machine root and the remotes beside it
    /// written in, over a cleared environment the way a scenario
    /// machine clears its own.
    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "`{remotes}` and `{root}` are contract facts, which the shim writes in the same way"
    )]
    fn git(home: &Path, root: &Path, args: &[&str]) -> crate::spawn::Transcript {
        let remotes = root.parent().unwrap().join("remotes");
        let git = shipped()
            .tools
            .into_iter()
            .find(|tool| tool.name == "git")
            .unwrap();
        let forward = git.forward.unwrap();
        let mut command = std::process::Command::new(&forward.program);
        command
            .args(args)
            .env_clear()
            .env("HOME", home)
            .env("PATH", "/usr/bin:/bin");
        for (name, value) in &forward.env {
            command.env(
                name,
                value
                    .replace("{remotes}", &remotes.display().to_string())
                    .replace("{root}", &root.display().to_string()),
            );
        }
        crate::spawn::piped(command, None, GIT).ok().unwrap()
    }

    /// The forwarded git has no network. A clone of an https URL
    /// nothing rewrites is refused by git itself, in its own words,
    /// before any connection. The URL names this computer's loopback,
    /// so even a scrub that failed could not reach past it.
    #[test]
    fn the_forwarded_git_refuses_the_network_in_its_own_words() {
        let scratch = tempfile::tempdir().unwrap();
        let into = scratch.path().join("clone");
        let refused = git(
            scratch.path(),
            &scratch.path().join("machine"),
            &[
                "clone",
                "--quiet",
                "https://127.0.0.1:9/drills/x.git",
                &into.display().to_string(),
            ],
        );
        assert_eq!(refused.code, 128, "{}", refused.text);
        assert!(
            refused.text.contains("transport 'https' not allowed"),
            "{}",
            refused.text
        );
        assert!(!into.exists());
    }

    /// A repository laid in the remotes directory is upstream to a
    /// forwarded git, by the github URL a config names, and the clone
    /// keeps the depth niwa's module clone asks for.
    #[test]
    fn the_forwarded_git_reaches_github_in_the_remotes_directory() {
        let scratch = tempfile::tempdir().unwrap();
        let home = scratch.path();
        let root = home.join("machine");
        let remotes = home.join("remotes");
        let upstream = remotes.join("drills/shared.git").display().to_string();
        let seed = home.join("seed");
        let at = seed.display().to_string();
        std::fs::create_dir_all(&seed).unwrap();
        std::fs::write(seed.join("init.luau"), "return {}\n").unwrap();
        for args in [
            vec!["init", "-q", "--bare", &upstream],
            vec!["-C", &at, "init", "-q"],
            vec!["-C", &at, "add", "-A"],
            vec!["-C", &at, "commit", "-qm", "one"],
            vec!["-C", &at, "tag", "v1"],
            vec!["-C", &at, "push", "-q", &upstream, "main", "v1"],
        ] {
            let ran = git(home, &root, &args);
            assert_eq!(ran.code, 0, "git {}: {}", args.join(" "), ran.text);
        }
        let into = home.join("clone");
        let cloned = git(
            home,
            &root,
            &[
                "clone",
                "--quiet",
                "--depth",
                "1",
                "--branch",
                "v1",
                "https://github.com/drills/shared.git",
                &into.display().to_string(),
            ],
        );
        assert_eq!(cloned.code, 0, "{}", cloned.text);
        assert!(into.join("init.luau").is_file());
        assert!(
            !cloned.text.contains("--depth is ignored"),
            "{}",
            cloned.text
        );
    }

    /// A machine's root stands on its scenario's ground, a temporary
    /// directory that may sit inside somebody's repository. The
    /// forwarded git looks for a repository no higher than the
    /// machine's root, so a call from the root, where a hand step
    /// stands, or from below it says so rather than answering for the
    /// repository outside. So does a call from the remotes directory
    /// beside the root. A repository inside the machine still answers.
    ///
    /// The root is spelled two ways, once through a link: a temporary
    /// directory on macOS is reached through one, and git resolves a
    /// ceiling's links before it compares the ceiling with where the
    /// call stands.
    #[test]
    fn the_forwarded_git_sees_no_repository_above_the_machine() {
        let scratch = tempfile::tempdir().unwrap();
        let outside = scratch.path().join("outside");
        let link = scratch.path().join("link");
        let home = outside.join("machine/home");
        let config = home.join(".config/niwa");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::create_dir_all(outside.join("remotes")).unwrap();
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let made = git(
            &home,
            &outside.join("machine"),
            &["-C", &outside.display().to_string(), "init", "-q"],
        );
        assert_eq!(made.code, 0, "{}", made.text);
        let made = git(
            &home,
            &outside.join("machine"),
            &["-C", &config.display().to_string(), "init", "-q"],
        );
        assert_eq!(made.code, 0, "{}", made.text);
        for spelled in [outside.join("machine"), link.join("machine")] {
            let beside = spelled.parent().unwrap().join("remotes");
            for from in [spelled.clone(), spelled.join("home"), beside] {
                let asked = git(
                    &home,
                    &spelled,
                    &["-C", &from.display().to_string(), "rev-parse", "--git-dir"],
                );
                assert_eq!(asked.code, 128, "{}: {}", from.display(), asked.text);
                assert!(
                    asked.text.contains("not a git repository"),
                    "{}: {}",
                    from.display(),
                    asked.text
                );
            }
            let inside = git(
                &home,
                &spelled,
                &[
                    "-C",
                    &spelled.join("home/.config/niwa").display().to_string(),
                    "rev-parse",
                    "--show-toplevel",
                ],
            );
            assert_eq!(inside.code, 0, "{}", inside.text);
            assert!(
                inside
                    .text
                    .trim_end()
                    .ends_with("/outside/machine/home/.config/niwa"),
                "{}",
                inside.text
            );
        }
    }

    /// Neither the person's global config nor the system's is read:
    /// every setting comes from the contract, since the directory the
    /// command stands in is no repository.
    #[test]
    fn the_forwarded_git_reads_no_config_of_the_persons() {
        let scratch = tempfile::tempdir().unwrap();
        let listed = git(
            scratch.path(),
            &scratch.path().join("machine"),
            &[
                "-C",
                &scratch.path().display().to_string(),
                "config",
                "--list",
                "--show-origin",
            ],
        );
        assert_eq!(listed.code, 0, "{}", listed.text);
        assert!(!listed.text.is_empty());
        for line in listed.text.lines() {
            assert!(line.starts_with("command line:"), "{line}");
        }
    }

    /// A commit of the same bytes has the same hash on every run, so a
    /// scenario may name one when its tree holds no stamp.
    #[test]
    fn a_forwarded_commit_of_the_same_bytes_has_one_hash() {
        let hash = || {
            let scratch = tempfile::tempdir().unwrap();
            let root = scratch.path().join("machine");
            let at = scratch.path().display().to_string();
            std::fs::write(scratch.path().join("init.luau"), "return {}\n").unwrap();
            for args in [
                vec!["-C", &at, "init", "-q"],
                vec!["-C", &at, "add", "init.luau"],
                vec!["-C", &at, "commit", "-qm", "one"],
            ] {
                let ran = git(scratch.path(), &root, &args);
                assert_eq!(ran.code, 0, "{}", ran.text);
            }
            git(scratch.path(), &root, &["-C", &at, "rev-parse", "HEAD"]).text
        };
        assert_eq!(hash(), hash());
    }
}
