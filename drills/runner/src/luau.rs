//! The strict Luau a drill file is read under.
//!
//! Strictness is the whole point. The chunk's environment is empty,
//! so every read and every write reaches a metamethod: a read falls
//! through to a private vocabulary table that raises on a word it
//! does not hold, and a write is refused outright. A misspelled word
//! is a red gate naming the word and the line, never a line that
//! quietly did something else, and no file can rebind a word to reach
//! past the checks behind it.

use std::time::{Duration, Instant};

use mlua::{Lua, Table, Value, VmState};

/// A drill file declares and computes nothing, so a file that has not
/// finished in five seconds is looping.
const TIME_LIMIT: Duration = Duration::from_secs(5);

/// Far past the few dozen tables a drill file builds, and still short
/// of a machine a runaway table could exhaust.
const MEMORY_LIMIT: usize = 64 * 1024 * 1024;

/// A virtual machine bounded in time and memory. `noun` names the
/// kind of file in a refusal.
pub fn interpreter(noun: &str) -> mlua::Result<Lua> {
    let lua = Lua::new();
    lua.set_memory_limit(MEMORY_LIMIT)?;
    let limit = Instant::now() + TIME_LIMIT;
    let kind = noun.to_string();
    lua.set_interrupt(move |_| {
        if Instant::now() < limit {
            Ok(VmState::Continue)
        } else {
            Err(mlua::Error::RuntimeError(format!(
                "the {kind} file ran past its time limit"
            )))
        }
    });
    Ok(lua)
}

/// The vocabulary behind the two guards, ready to be a chunk's whole
/// environment.
pub fn environment(lua: &Lua, words: Table, noun: &str) -> mlua::Result<Table> {
    // A vocabulary that coins words of its own arrives with a rule for
    // them already on it. The flat refusal stands in when it does not.
    if words.metatable().is_none() {
        let unknown = lua.create_table()?;
        let kind = noun.to_string();
        unknown.set(
            "__index",
            lua.create_function(
                move |_, (_, word): (Table, String)| -> mlua::Result<Value> {
                    Err(unknown_word(&kind, &word))
                },
            )?,
        )?;
        words.set_metatable(Some(unknown))?;
    }

    // The chunk never holds the vocabulary table itself. An empty
    // environment has nothing to rawset over, so a file that assigns
    // to a word meets the refusal instead of replacing the word and
    // the checks behind it.
    let environment = lua.create_table()?;
    let guard = lua.create_table()?;
    guard.set("__index", words)?;
    let kind = noun.to_string();
    guard.set(
        "__newindex",
        lua.create_function(
            move |_, (_, word, _): (Table, String, Value)| -> mlua::Result<()> {
                Err(mlua::Error::RuntimeError(format!(
                    "a {kind} file declares and never assigns: {word}"
                )))
            },
        )?,
    )?;
    environment.set_metatable(Some(guard))?;
    Ok(environment)
}

/// The one refusal for a word no vocabulary holds. A file that coins
/// words says no the same way the flat refusal does.
pub fn unknown_word(noun: &str, word: &str) -> mlua::Error {
    mlua::Error::RuntimeError(format!("unknown {noun} word: {word}"))
}

/// Refuse every key outside the known set, naming the key. A table
/// that quietly ignored `snapsot` would assert nothing, and say so to
/// nobody.
pub fn only(table: &Table, known: &[&str], whose: &str, id: &str) -> Result<(), String> {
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

pub fn text(table: &Table, key: &str, whose: &str, id: &str) -> Result<String, String> {
    table
        .get::<String>(key)
        .map_err(|error| broke(id, &format!("{whose} needs {key}: {error}")))
}

pub fn broke(id: &str, detail: &str) -> String {
    format!("{id}.luau: {detail}")
}
