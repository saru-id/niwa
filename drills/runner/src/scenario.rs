//! A scenario file: the vocabulary it may use, and the strict parse
//! of the table it returns.
//!
//! Strictness is the whole point. Every word a scenario may say lives
//! in one environment table whose metatable raises on anything else,
//! so a misspelled step is a red gate naming the word and the line,
//! never a step that quietly did something else.

use std::path::Path;
use std::time::{Duration, Instant};

use mlua::{Lua, Table, Value, VmState};

/// A scenario file declares steps and computes nothing, so a file
/// that has not finished in five seconds is looping.
const TIME_LIMIT: Duration = Duration::from_secs(5);

/// Far past the few dozen tables a scenario file builds, and still
/// short of a machine a runaway table could exhaust.
const MEMORY_LIMIT: usize = 64 * 1024 * 1024;

pub fn load(path: &Path) -> Result<(), String> {
    let id = path
        .file_stem()
        .map(|id| id.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{} is not a scenario file", path.display()))?;
    let source =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    evaluate(&source, &id)
}

/// Evaluate the file against the vocabulary, then read what it
/// returned. The id is the file's stem, so the read can hold the
/// scenario to the name of the file it lives in.
fn evaluate(source: &str, id: &str) -> Result<(), String> {
    let lua = Lua::new();
    let broke = |error: mlua::Error| format!("{id}.luau: {error}");
    lua.set_memory_limit(MEMORY_LIMIT).map_err(broke)?;

    let limit = Instant::now() + TIME_LIMIT;
    lua.set_interrupt(move |_| {
        if Instant::now() < limit {
            Ok(VmState::Continue)
        } else {
            Err(mlua::Error::RuntimeError(
                "the scenario file ran past its time limit".to_string(),
            ))
        }
    });

    let words = vocabulary(&lua).map_err(broke)?;
    let header: Table = lua
        .load(source)
        .set_name(format!("@{id}.luau"))
        .set_environment(words)
        .call(())
        .map_err(broke)?;
    read(&header, id)
}

/// Every word a scenario file may say. Each one returns a plain table
/// carrying a `kind`; all the checking is here in Rust, so the
/// vocabulary stays something a person reads in one screen.
fn vocabulary(lua: &Lua) -> mlua::Result<Table> {
    let words = lua.create_table()?;
    words.set(
        "scenario",
        lua.create_function(|_, header: Table| Ok(header))?,
    )?;

    let given = lua.create_table()?;
    given.set(
        "config",
        lua.create_function(|lua, source: String| {
            let step = lua.create_table()?;
            step.set("kind", "config")?;
            step.set("source", source)?;
            Ok(step)
        })?,
    )?;
    words.set("given", given)?;

    // A run step answers a call of its own, so `run "niwa check"` and
    // `run "niwa apply" { … }` are both whole steps.
    words.set(
        "run",
        lua.create_function(|lua, command: String| {
            let step = lua.create_table()?;
            step.set("kind", "run")?;
            step.set("command", command)?;
            let meta = lua.create_table()?;
            meta.set(
                "__call",
                lua.create_function(|_, (step, options): (Table, Table)| {
                    step.set("options", options)?;
                    Ok(step)
                })?,
            )?;
            step.set_metatable(Some(meta))?;
            Ok(step)
        })?,
    )?;

    words.set(
        "send",
        lua.create_function(|lua, keys: String| {
            let turn = lua.create_table()?;
            turn.set("kind", "send")?;
            turn.set("keys", keys)?;
            Ok(turn)
        })?,
    )?;

    words.set("expect", expect_word(lua)?)?;

    let guard = lua.create_table()?;
    guard.set(
        "__index",
        lua.create_function(|_, (_, word): (Table, String)| -> mlua::Result<Value> {
            Err(mlua::Error::RuntimeError(format!(
                "unknown scenario word: {word}"
            )))
        })?,
    )?;
    guard.set(
        "__newindex",
        lua.create_function(
            |_, (_, word, _): (Table, String, Value)| -> mlua::Result<()> {
                Err(mlua::Error::RuntimeError(format!(
                    "a scenario file declares and never assigns: {word}"
                )))
            },
        )?,
    )?;
    words.set_metatable(Some(guard))?;
    Ok(words)
}

/// `expect "text"` is a turn; `expect.file(path)` opens an assertion.
fn expect_word(lua: &Lua) -> mlua::Result<Table> {
    let expect = lua.create_table()?;
    expect.set(
        "file",
        lua.create_function(|lua, path: String| {
            let assertion = lua.create_table()?;
            assertion.set("path", path)?;
            let methods = lua.create_table()?;
            methods.set(
                "exists",
                lua.create_function(|lua, this: Table| file_step(lua, &this, true))?,
            )?;
            methods.set(
                "absent",
                lua.create_function(|lua, this: Table| file_step(lua, &this, false))?,
            )?;
            let meta = lua.create_table()?;
            meta.set("__index", methods)?;
            assertion.set_metatable(Some(meta))?;
            Ok(assertion)
        })?,
    )?;
    let meta = lua.create_table()?;
    meta.set(
        "__call",
        lua.create_function(|lua, (_, wanted): (Table, String)| {
            let turn = lua.create_table()?;
            turn.set("kind", "expect")?;
            turn.set("text", wanted)?;
            Ok(turn)
        })?,
    )?;
    expect.set_metatable(Some(meta))?;
    Ok(expect)
}

fn file_step(lua: &Lua, assertion: &Table, present: bool) -> mlua::Result<Table> {
    let step = lua.create_table()?;
    step.set("kind", "file")?;
    step.set("path", assertion.get::<String>("path")?)?;
    step.set("present", present)?;
    Ok(step)
}

fn read(header: &Table, id: &str) -> Result<(), String> {
    only(
        header,
        &["name", "cites", "base", "steps"],
        "the scenario",
        id,
    )?;

    let name = text(header, "name", "the scenario", id)?;
    if name != id {
        return Err(broke(
            id,
            &format!("the scenario is named \"{name}\" but the file is {id}.luau"),
        ));
    }

    // The other base states have no meaning at this version, and a
    // scenario that asked for one must hear so.
    let base = text(header, "base", "the scenario", id)?;
    if base != "lived-in" {
        return Err(broke(
            id,
            &format!("base \"{base}\" is not built; the one base state is \"lived-in\""),
        ));
    }

    cites(header, id)?;

    let listed: Table = header
        .get("steps")
        .map_err(|error| broke(id, &format!("the scenario has no steps: {error}")))?;
    for step in listed.sequence_values::<Table>() {
        let step = step.map_err(|error| broke(id, &format!("a step is not a step: {error}")))?;
        step_is_whole(&step, id)?;
    }
    Ok(())
}

/// Claims matrix rows read `C07-02`; anything else cites nothing.
fn cites(header: &Table, id: &str) -> Result<(), String> {
    let listed: Table = header
        .get("cites")
        .map_err(|error| broke(id, &format!("the scenario cites nothing: {error}")))?;
    for cite in listed.sequence_values::<String>() {
        let cite = cite.map_err(|error| broke(id, &format!("a cite is not text: {error}")))?;
        let shape: Vec<char> = cite.chars().collect();
        let shaped = shape.len() == 6
            && shape[0] == 'C'
            && shape[3] == '-'
            && shape[1..3].iter().all(char::is_ascii_digit)
            && shape[4..6].iter().all(char::is_ascii_digit);
        if !shaped {
            return Err(broke(
                id,
                &format!("the cite \"{cite}\" is not shaped like C07-02"),
            ));
        }
    }
    Ok(())
}

fn step_is_whole(step: &Table, id: &str) -> Result<(), String> {
    let kind = text(step, "kind", "a step", id)?;
    match kind.as_str() {
        "config" => text(step, "source", "a config step", id).map(drop),
        "file" => text(step, "path", "a file assertion", id).map(drop),
        "run" => run_is_whole(step, id),
        other => Err(broke(id, &format!("unknown step: {other}"))),
    }
}

fn run_is_whole(step: &Table, id: &str) -> Result<(), String> {
    command(&text(step, "command", "a run step", id)?, id)?;
    match step.get::<Option<Table>>("options") {
        Ok(Some(options)) => options_are_whole(&options, id),
        Ok(None) => Ok(()),
        Err(error) => Err(broke(id, &format!("a run step: {error}"))),
    }
}

/// The command is split on plain whitespace. A quote is refused
/// rather than half-honored, because a scenario that looks quoted and
/// is not would pass the wrong argument in silence.
fn command(command: &str, id: &str) -> Result<(), String> {
    if command.contains('"') || command.contains('\'') {
        return Err(broke(
            id,
            &format!("the command `{command}` holds a quote, which this runner does not split"),
        ));
    }
    if command.split_ascii_whitespace().next() != Some("niwa") {
        return Err(broke(
            id,
            &format!("the command `{command}` does not start with niwa"),
        ));
    }
    Ok(())
}

fn options_are_whole(options: &Table, id: &str) -> Result<(), String> {
    only(
        options,
        &["exit", "deadline", "snapshot", "tty"],
        "a run step",
        id,
    )?;
    options
        .get::<Option<i32>>("exit")
        .map_err(|error| broke(id, &format!("exit: {error}")))?;
    options
        .get::<Option<String>>("snapshot")
        .map_err(|error| broke(id, &format!("snapshot: {error}")))?;
    if let Some(spelled) = options
        .get::<Option<String>>("deadline")
        .map_err(|error| broke(id, &format!("deadline: {error}")))?
    {
        deadline(&spelled, id)?;
    }
    if let Some(turns) = options
        .get::<Option<Table>>("tty")
        .map_err(|error| broke(id, &format!("tty: {error}")))?
    {
        for turn in turns.sequence_values::<Table>() {
            let turn = turn.map_err(|error| broke(id, &format!("tty: {error}")))?;
            turn_is_whole(&turn, id)?;
        }
    }
    Ok(())
}

fn turn_is_whole(turn: &Table, id: &str) -> Result<(), String> {
    let kind = text(turn, "kind", "a tty turn", id)?;
    match kind.as_str() {
        "expect" => text(turn, "text", "a tty turn", id).map(drop),
        "send" => text(turn, "keys", "a tty turn", id).map(drop),
        other => Err(broke(
            id,
            &format!("a tty list holds {other}, and holds only expect and send"),
        )),
    }
}

/// `30s` or `250ms`, and nothing else: a bare number leaves the unit
/// to whoever reads it next.
fn deadline(spelled: &str, id: &str) -> Result<Duration, String> {
    let unmeasured = || {
        broke(
            id,
            &format!("the deadline \"{spelled}\" is not <n>s or <n>ms"),
        )
    };
    if let Some(number) = spelled.strip_suffix("ms") {
        return number
            .parse()
            .map(Duration::from_millis)
            .map_err(|_| unmeasured());
    }
    spelled
        .strip_suffix('s')
        .ok_or_else(unmeasured)?
        .parse()
        .map(Duration::from_secs)
        .map_err(|_| unmeasured())
}

/// Refuse every key outside the known set, naming the key. A table
/// that quietly ignored `snapsot` would assert nothing, and say so to
/// nobody.
fn only(table: &Table, known: &[&str], whose: &str, id: &str) -> Result<(), String> {
    for pair in table.pairs::<Value, Value>() {
        let (key, _) = pair.map_err(|error| broke(id, &format!("{whose}: {error}")))?;
        match key.as_string().map(mlua::LuaString::to_string_lossy) {
            Some(name) if known.contains(&name.as_str()) => {}
            Some(name) => return Err(broke(id, &format!("unknown key in {whose}: {name}"))),
            None => {
                return Err(broke(id, &format!("{whose} holds a key that is not text")));
            }
        }
    }
    Ok(())
}

fn text(table: &Table, key: &str, whose: &str, id: &str) -> Result<String, String> {
    table
        .get::<String>(key)
        .map_err(|error| broke(id, &format!("{whose} needs {key}: {error}")))
}

fn broke(id: &str, detail: &str) -> String {
    format!("{id}.luau: {detail}")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn header(body: &str) -> String {
        format!(
            "return scenario {{\n\
             \tname = \"walk\",\n\
             \tcites = {{ \"C07-02\" }},\n\
             \tbase = \"lived-in\",\n\
             {body}\n\
             }}\n"
        )
    }

    fn refusal(source: &str) -> String {
        evaluate(source, "walk").unwrap_err()
    }

    #[test]
    fn a_whole_scenario_reads() {
        let source = header(
            "\tsteps = {\n\
             \t\tgiven.config [[niwa.file(\"~/.zshrc\")]],\n\
             \t\trun \"niwa apply\" {\n\
             \t\t\ttty = { expect \"apply 1 change?\", send \"y\" },\n\
             \t\t\tsnapshot = \"asks\",\n\
             \t\t\tdeadline = \"250ms\",\n\
             \t\t},\n\
             \t\texpect.file(\"~/.zshrc\"):exists(),\n\
             \t\texpect.file(\"~/.hushlogin\"):absent(),\n\
             \t},",
        );
        assert_eq!(evaluate(&source, "walk"), Ok(()));
    }

    #[test]
    fn an_unknown_word_names_itself() {
        let source = header("\tsteps = { expct \"nothing\" },");
        assert!(
            refusal(&source).contains("unknown scenario word: expct"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_assignment_is_refused() {
        let source = format!("shortcut = run\n{}", header("\tsteps = {},"));
        assert!(
            refusal(&source).contains("never assigns: shortcut"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_unknown_header_key_names_itself() {
        let source = header("\tsteps = {},\n\tflavor = \"salt\",");
        assert!(
            refusal(&source).contains("unknown key in the scenario: flavor"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_unknown_run_option_names_itself() {
        let source = header("\tsteps = { run \"niwa check\" { snapsot = \"x\" } },");
        assert!(
            refusal(&source).contains("unknown key in a run step: snapsot"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_quoted_command_is_refused() {
        let source = header("\tsteps = { run \"niwa apply --only \\\"shell\\\"\" },");
        assert!(
            refusal(&source).contains("holds a quote"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_command_that_is_not_niwa_is_refused() {
        let source = header("\tsteps = { run \"git status\" },");
        assert!(
            refusal(&source).contains("does not start with niwa"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_malformed_cite_names_itself() {
        let source = "return scenario {\n\
             \tname = \"walk\",\n\
             \tcites = { \"C7-2\" },\n\
             \tbase = \"lived-in\",\n\
             \tsteps = {},\n\
             }\n";
        assert!(
            refusal(source).contains("the cite \"C7-2\" is not shaped like C07-02"),
            "{}",
            refusal(source)
        );
    }

    #[test]
    fn another_base_state_is_refused() {
        let source = "return scenario {\n\
             \tname = \"walk\",\n\
             \tcites = { \"C07-02\" },\n\
             \tbase = \"pristine\",\n\
             \tsteps = {},\n\
             }\n";
        assert!(
            refusal(source).contains("base \"pristine\" is not built"),
            "{}",
            refusal(source)
        );
    }

    #[test]
    fn the_name_must_be_the_file_stem() {
        let source = header("\tsteps = {},");
        let refused = evaluate(&source, "the-walk").unwrap_err();
        assert!(
            refused.contains("named \"walk\" but the file is the-walk.luau"),
            "{refused}"
        );
    }

    #[test]
    fn a_deadline_needs_its_unit() {
        let source = header("\tsteps = { run \"niwa check\" { deadline = \"30\" } },");
        assert!(
            refusal(&source).contains("the deadline \"30\" is not <n>s or <n>ms"),
            "{}",
            refusal(&source)
        );
    }
}
