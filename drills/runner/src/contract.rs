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
    Answer, Behaving, Clause, Effect, Entry, Fixture, Inventory, Item, Kind, Knob, Predicate,
    Respond, Tool, Word,
};
use crate::luau;
use crate::scenario::Binding;

/// The facts every template may name, whatever the tool. `{uid}` is
/// the user id that owns the machine's home; `{brew_prefix}` is the
/// package prefix the machine's environment points at.
const MACHINE_FACTS: [&str; 2] = ["uid", "brew_prefix"];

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
            // `EXEMPT.luau` lives here because it is the other half of
            // the same question: what a machine answers for, and what
            // it deliberately does not. It holds no invocation shape
            // niwa makes, so it is no tool's contract.
            .filter(|path| path.file_stem().is_some_and(|held| held != "EXEMPT"))
            .collect();
        files.sort();
        let mut tools = Vec::new();
        for file in &files {
            tools.push(compile(file)?);
        }
        Ok(Self { tools, shim })
    }

    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    pub fn shim(&self) -> &Path {
        &self.shim
    }

    /// Every tool the machines answer for, whether or not it has
    /// entries: a file that names only knobs is still a tool name.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.tools.iter().map(|tool| tool.name.as_str())
    }

    /// Every tool a machine plants a shim for. A file that names only
    /// knobs answers nothing and nothing links to it, so no command
    /// naming that word could ever be mistaken for a call niwa made.
    pub fn inventoried(&self) -> impl Iterator<Item = &str> {
        self.tools
            .iter()
            .filter(|tool| !tool.entries.is_empty())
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
    pub fn behaviors(&self, world: &[Binding]) -> Result<Vec<Behaving>, String> {
        let mut behaviors = Vec::new();
        for binding in world {
            let Some(tool) = self.tools.iter().find(|held| held.name == binding.tool) else {
                return Err(format!(
                    "the world wounds {}, and drills/contracts holds no such tool",
                    binding.tool
                ));
            };
            let entries: Vec<String> =
                tool.entries
                    .iter()
                    .filter(|entry| {
                        binding.verb.as_ref().is_none_or(|asked| {
                            verb(entry).is_some_and(|held| same_verb(held, asked))
                        })
                    })
                    .map(|entry| entry.name.clone())
                    .collect();
            if entries.is_empty() {
                return Err(format!(
                    "the world wounds {} {}, and no entry of that tool starts with it",
                    binding.tool,
                    binding.verb.as_deref().unwrap_or("any")
                ));
            }
            if let Some(refusal) = binding.behavior.refusal()
                && !tool.refusals.contains_key(refusal)
            {
                return Err(format!(
                    "the world asks {} to {}, and its contract holds no {refusal} refusal",
                    binding.tool,
                    binding.behavior.spelled()
                ));
            }
            behaviors.push(Behaving {
                tool: binding.tool.clone(),
                entries,
                behavior: binding.behavior,
                step: binding.step,
            });
        }
        Ok(behaviors)
    }

    /// The control directory and one symlink per inventoried tool.
    /// The name the symlink carries is what tells the shim which tool
    /// it was called as, so the link name and the contract's `tool`
    /// are the same word.
    pub fn plant(&self, root: &Path, behaviors: Vec<Behaving>) -> Result<(), String> {
        let control = root.join("drill");
        std::fs::create_dir_all(&control)
            .map_err(|error| format!("the control directory was not built: {error}"))?;
        let inventory = Inventory {
            tools: self.tools.clone(),
            behaviors,
        };
        let rendered = serde_json::to_string(&inventory)
            .map_err(|error| format!("the inventory did not render: {error}"))?;
        std::fs::write(control.join("inventory.json"), rendered)
            .map_err(|error| format!("the inventory was not written: {error}"))?;
        for tool in &self.tools {
            // A file that names knobs rather than invocations answers
            // nothing, so nothing on the machine links to it.
            if tool.entries.is_empty() {
                continue;
            }
            let link = root.join("bin").join(&tool.name);
            std::os::unix::fs::symlink(&self.shim, &link)
                .map_err(|error| format!("{} was not linked: {error}", link.display()))?;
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
fn vocabulary(lua: &mlua::Lua) -> mlua::Result<Table> {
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
    words.set("fs", fs)?;
    Ok(words)
}

fn read(header: &Table, id: &str) -> Result<Tool, String> {
    luau::only(
        header,
        &["tool", "fixtures", "refusals", "entries", "knobs"],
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
    let entries = entries_of(header, &fixtures, &facts, id)?;
    Ok(Tool {
        name,
        fixtures,
        refusals,
        entries,
        knobs,
    })
}

/// The names a template may hold before any entry binds a word: the
/// machine's own facts, and every fixture that is a single word.
fn machine_facts(fixtures: &BTreeMap<String, Fixture>) -> BTreeSet<String> {
    let mut facts: BTreeSet<String> = MACHINE_FACTS.iter().map(ToString::to_string).collect();
    for (name, fixture) in fixtures {
        if matches!(fixture, Fixture::Word(_)) {
            facts.insert(name.clone());
        }
    }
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
        luau::only(&knob, &["name", "cite", "value"], "a knob", id)?;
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
        let entry = entry_of(&entry, fixtures, facts, id)?;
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

fn entry_of(
    entry: &Table,
    fixtures: &BTreeMap<String, Fixture>,
    facts: &BTreeSet<String>,
    id: &str,
) -> Result<Entry, String> {
    luau::only(
        entry,
        &[
            "name", "cite", "argv", "types", "respond", "each", "item", "exit",
        ],
        "an entry",
        id,
    )?;
    let name = luau::text(entry, "name", "an entry", id)?;
    let cite = cite_of(&luau::text(entry, "cite", "an entry", id)?, &name, id)?;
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
    let answer = answer_of(entry, fixtures, &facts, &name, id)?;
    Ok(Entry {
        name,
        cite,
        argv,
        answer,
    })
}

fn answer_of(
    entry: &Table,
    fixtures: &BTreeMap<String, Fixture>,
    facts: &BTreeSet<String>,
    name: &str,
    id: &str,
) -> Result<Answer, String> {
    let each = entry
        .get::<Option<String>>("each")
        .map_err(|error| luau::broke(id, &format!("entry {name}: each: {error}")))?;
    let responds = entry
        .get::<Option<Table>>("respond")
        .map_err(|error| luau::broke(id, &format!("entry {name}: respond: {error}")))?;
    match (each, responds) {
        (Some(_), Some(_)) => Err(luau::broke(
            id,
            &format!("entry {name} both responds and answers per item; it does one or the other"),
        )),
        (None, Some(table)) => says_of(&table, fixtures, facts, name, id),
        (Some(label), None) => each_of(entry, &label, fixtures, facts, name, id),
        (None, None) => Err(luau::broke(
            id,
            &format!("entry {name} needs respond, or each and item"),
        )),
    }
}

/// `respond = { exit = 0 }` is one answer; a list of clauses is an
/// answer per condition, and the first whose condition holds wins.
fn says_of(
    table: &Table,
    fixtures: &BTreeMap<String, Fixture>,
    facts: &BTreeSet<String>,
    name: &str,
    id: &str,
) -> Result<Answer, String> {
    if table.raw_len() == 0 {
        return Ok(Answer::Says(vec![Clause {
            when: Predicate::Otherwise,
            respond: respond_of(table, facts, &format!("entry {name}"), id)?,
        }]));
    }
    let mut clauses = Vec::new();
    for clause in table.sequence_values::<Table>() {
        let clause =
            clause.map_err(|error| luau::broke(id, &format!("entry {name}: respond: {error}")))?;
        luau::only(
            &clause,
            &["when", "exit", "stdout", "stderr"],
            "a clause",
            id,
        )?;
        clauses.push(Clause {
            when: predicate_of(&clause, fixtures, facts, name, id)?,
            respond: respond_of(&clause, facts, &format!("entry {name}"), id)?,
        });
    }
    ends_open(clauses.iter().map(|clause| &clause.when), name, id)?;
    Ok(Answer::Says(clauses))
}

fn each_of(
    entry: &Table,
    label: &str,
    fixtures: &BTreeMap<String, Fixture>,
    facts: &BTreeSet<String>,
    name: &str,
    id: &str,
) -> Result<Answer, String> {
    let listed: Table = entry
        .get("item")
        .map_err(|error| luau::broke(id, &format!("entry {name} needs item: {error}")))?;
    // Inside an item clause the word being answered about is `{item}`.
    let mut facts = facts.clone();
    facts.insert("item".to_string());
    let mut clauses = Vec::new();
    for clause in listed.sequence_values::<Table>() {
        let clause =
            clause.map_err(|error| luau::broke(id, &format!("entry {name}: item: {error}")))?;
        luau::only(
            &clause,
            &["when", "failed", "stderr", "effect"],
            "an item clause",
            id,
        )?;
        clauses.push(Item {
            when: predicate_of(&clause, fixtures, &facts, name, id)?,
            failed: clause
                .get::<Option<bool>>("failed")
                .map_err(|error| luau::broke(id, &format!("entry {name}: failed: {error}")))?
                .unwrap_or(false),
            stderr: template(&clause, "stderr", &facts, &format!("entry {name}"), id)?,
            effect: effects_of(&clause, &facts, name, id)?,
        });
    }
    ends_open(clauses.iter().map(|clause| &clause.when), name, id)?;
    let exit: Table = entry
        .get("exit")
        .map_err(|error| luau::broke(id, &format!("entry {name} needs exit: {error}")))?;
    luau::only(&exit, &["ok", "any_failed"], "an exit", id)?;
    Ok(Answer::Each {
        label: label.to_string(),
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

fn predicate_of(
    clause: &Table,
    fixtures: &BTreeMap<String, Fixture>,
    facts: &BTreeSet<String>,
    name: &str,
    id: &str,
) -> Result<Predicate, String> {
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
        other => Err(luau::broke(
            id,
            &format!("entry {name}: {other} is no condition"),
        )),
    }
}

fn effects_of(
    clause: &Table,
    facts: &BTreeSet<String>,
    name: &str,
    id: &str,
) -> Result<Vec<Effect>, String> {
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
        if kind != "write" {
            return Err(luau::broke(
                id,
                &format!("entry {name}: {kind} is no effect"),
            ));
        }
        effects.push(Effect::Write {
            path: template(&effect, "path", facts, &format!("entry {name}"), id)?,
            content: template(&effect, "content", facts, &format!("entry {name}"), id)?,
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
fn cite_of(cite: &str, name: &str, id: &str) -> Result<String, String> {
    let shaped = cite
        .split_once(':')
        .is_some_and(|(path, symbol)| !path.is_empty() && !symbol.is_empty());
    if shaped {
        return Ok(cite.to_string());
    }
    Err(luau::broke(
        id,
        &format!("entry {name} cites \"{cite}\", and a cite is path:symbol"),
    ))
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
            assert!(source.contains(symbol), "{tool}: {named} names no symbol");
        }
    }

    fn shipped() -> Contracts {
        Contracts::load(&Path::new(REPO).join("drills/contracts"), PathBuf::new()).unwrap()
    }

    fn wound(tool: &str, verb: Option<&str>, behavior: Behavior) -> String {
        shipped()
            .behaviors(&[Binding {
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
            .behaviors(&[Binding {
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
}
