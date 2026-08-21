//! A contract file: every invocation niwa makes of one tool, and what
//! that tool answers.
//!
//! The contracts are everything a scenario's machine offers. Every
//! tool on the machine's PATH is a symlink to the shim, and the shim
//! answers from here, so an argv shape no contract holds is a failure
//! rather than a fall-through to the developer's own tools.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mlua::Table;

use crate::inventory::{Entry, Inventory, Kind, Respond, Tool, Word};
use crate::luau;

/// The compiled contracts, and the binary that answers from them.
pub struct Contracts {
    inventory: Inventory,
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
        Ok(Self {
            inventory: Inventory { tools },
            shim,
        })
    }

    pub fn tools(&self) -> &[Tool] {
        &self.inventory.tools
    }

    pub fn shim(&self) -> &Path {
        &self.shim
    }

    /// The control directory and one symlink per inventoried tool.
    /// The name the symlink carries is what tells the shim which tool
    /// it was called as, so the link name and the contract's `tool`
    /// are the same word.
    pub fn plant(&self, root: &Path) -> Result<(), String> {
        let control = root.join("drill");
        std::fs::create_dir_all(&control)
            .map_err(|error| format!("the control directory was not built: {error}"))?;
        let inventory = serde_json::to_string(&self.inventory)
            .map_err(|error| format!("the inventory did not render: {error}"))?;
        std::fs::write(control.join("inventory.json"), inventory)
            .map_err(|error| format!("the inventory was not written: {error}"))?;
        for tool in &self.inventory.tools {
            let link = root.join("bin").join(&tool.name);
            std::os::unix::fs::symlink(&self.shim, &link)
                .map_err(|error| format!("{} was not linked: {error}", link.display()))?;
        }
        Ok(())
    }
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
/// plain table it was given; all the checking is here in Rust, so the
/// vocabulary stays something a person reads in one screen.
fn vocabulary(lua: &mlua::Lua) -> mlua::Result<Table> {
    let words = lua.create_table()?;
    words.set(
        "contract",
        lua.create_function(|_, header: Table| Ok(header))?,
    )?;
    words.set("entry", lua.create_function(|_, entry: Table| Ok(entry))?)?;
    Ok(words)
}

fn read(header: &Table, id: &str) -> Result<Tool, String> {
    luau::only(header, &["tool", "entries"], "the contract", id)?;
    let name = luau::text(header, "tool", "the contract", id)?;
    if name != id {
        return Err(luau::broke(
            id,
            &format!("the contract is for \"{name}\" but the file is {id}.luau"),
        ));
    }
    let listed: Table = header
        .get("entries")
        .map_err(|error| luau::broke(id, &format!("the contract has no entries: {error}")))?;
    let mut entries: Vec<Entry> = Vec::new();
    for entry in listed.sequence_values::<Table>() {
        let entry = entry
            .map_err(|error| luau::broke(id, &format!("an entry is not an entry: {error}")))?;
        let entry = entry_of(&entry, id)?;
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
    Ok(Tool { name, entries })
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

fn entry_of(entry: &Table, id: &str) -> Result<Entry, String> {
    luau::only(
        entry,
        &["name", "cite", "argv", "types", "respond"],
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
    let respond = respond_of(entry, &name, id)?;
    Ok(Entry {
        name,
        cite,
        argv,
        respond,
    })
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

fn respond_of(entry: &Table, name: &str, id: &str) -> Result<Respond, String> {
    let table: Table = entry
        .get("respond")
        .map_err(|error| luau::broke(id, &format!("entry {name} needs respond: {error}")))?;
    luau::only(&table, &["exit", "stdout", "stderr"], "a response", id)?;
    let field = |key: &str| -> Result<String, String> {
        table
            .get::<Option<String>>(key)
            .map(Option::unwrap_or_default)
            .map_err(|error| luau::broke(id, &format!("entry {name}: {key}: {error}")))
    };
    let spelled = table
        .get::<Option<i64>>("exit")
        .map_err(|error| luau::broke(id, &format!("entry {name}: exit: {error}")))?
        .unwrap_or(0);
    // A process exit code is one byte. A contract naming anything
    // else would be truncated by the operating system instead.
    let exit = u8::try_from(spelled).map_err(|_| {
        luau::broke(
            id,
            &format!("entry {name} exits {spelled}, and an exit code is 0 to 255"),
        )
    })?;
    Ok(Respond {
        exit,
        stdout: field("stdout")?,
        stderr: field("stderr")?,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// The repository root, as `main.rs` fixes it.
    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    fn refusal(source: &str) -> String {
        evaluate(source, "brew").err().unwrap()
    }

    fn header(body: &str) -> String {
        format!("return contract {{\n\ttool = \"brew\",\n{body}\n}}\n")
    }

    /// Freeze: every entry the drills ship is named and cited, and
    /// every cite resolves to a symbol still in the file it names.
    /// Without this the inventory drifts from niwa in silence.
    #[test]
    fn every_cite_resolves() {
        let root = Path::new(REPO);
        let contracts = Contracts::load(&root.join("drills/contracts"), PathBuf::new()).unwrap();
        assert!(!contracts.inventory.tools.is_empty());
        for tool in &contracts.inventory.tools {
            for entry in &tool.entries {
                assert!(
                    !entry.name.starts_with("TODO"),
                    "{}: entry {} is still a proposal",
                    tool.name,
                    entry.name
                );
                let (path, symbol) = entry.cite.split_once(':').unwrap();
                let source = std::fs::read_to_string(root.join(path))
                    .unwrap_or_else(|_| panic!("{}: {} names no file", tool.name, entry.cite));
                assert!(
                    source.contains(symbol),
                    "{}: {} names no symbol in that file",
                    tool.name,
                    entry.cite
                );
            }
        }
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
        assert_eq!(tool.entries[0].respond.exit, 0);
        assert_eq!(tool.entries[0].respond.stderr, "");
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
             \t\trespond = { exit = 0 }, effect = {},\n\
             \t} },",
        );
        assert!(
            refusal(&source).contains("unknown key in an entry: effect"),
            "{}",
            refusal(&source)
        );
    }
}
