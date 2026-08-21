//! The `/bin/sh -c` interior, and the guard that keeps its exemption
//! sound.
//!
//! A command a config hands to `exec` reaches its tools the way a
//! shell does: `src/exec.rs` spawns `/bin/sh` by absolute path, so the
//! shell itself never reaches a shim, and every bare name inside it
//! resolves on PATH. A machine's PATH leads with the directory of
//! shims, and a machine plants one shim per inventoried tool, so an
//! interior tool nothing inventories resolves past that directory to
//! the real `/usr/bin` or `/bin`. That is the exemption: it is the
//! shape of the machine, not a rule anything enforces.
//!
//! What keeps it sound is this guard. A user command naming an
//! inventoried tool would reach a shim, and the ledger would hold that
//! call beside the ones niwa made with nothing to tell them apart. So
//! a scenario whose config names one is refused before its machine is
//! built.

use std::path::Path;

use mlua::Table;

use crate::luau;
use crate::report::Trouble;
use crate::scenario::Step;

/// Where the interior shapes are written down, from the repository
/// root.
pub const LIST: &str = "drills/contracts/EXEMPT.luau";

/// One invocation shape nothing inventories, and where it comes from.
///
/// A shape is here because the tool is reached from inside a command
/// niwa was told to run, not because it is excused from anything: a
/// tool niwa spawns itself gets a contract entry.
pub struct Exempt {
    pub tool: String,
    /// The arguments, as `drills harvest` generalizes them.
    pub argv: Vec<String>,
    /// The drill that produces the shape, by file stem.
    pub drill: String,
    /// The config line inside that drill which spawns it.
    pub line: String,
}

/// The written-down shapes, in file order.
pub fn load(path: &Path) -> Result<Vec<Exempt>, String> {
    let id = "EXEMPT";
    let source =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let raised = |error: mlua::Error| format!("{id}.luau: {error}");
    let lua = luau::interpreter("exemption").map_err(raised)?;
    let words = lua.create_table().map_err(raised)?;
    words
        .set(
            "exempt",
            lua.create_function(|_, held: Table| Ok(held))
                .map_err(raised)?,
        )
        .map_err(raised)?;
    let environment = luau::environment(&lua, words, "exemption").map_err(raised)?;
    let listed: Table = lua
        .load(source)
        .set_name(format!("@{id}.luau"))
        .set_environment(environment)
        .call(())
        .map_err(raised)?;
    let mut held = Vec::new();
    for shape in listed.sequence_values::<Table>() {
        let shape = shape.map_err(|error| luau::broke(id, &format!("a shape: {error}")))?;
        luau::only(&shape, &["tool", "argv", "drill", "line"], "a shape", id)?;
        let tool = luau::text(&shape, "tool", "a shape", id)?;
        let listed: Table = shape
            .get("argv")
            .map_err(|error| luau::broke(id, &format!("shape {tool}: argv: {error}")))?;
        let mut argv = Vec::new();
        for word in listed.sequence_values::<String>() {
            argv.push(word.map_err(|error| luau::broke(id, &format!("shape {tool}: {error}")))?);
        }
        held.push(Exempt {
            tool,
            argv,
            drill: luau::text(&shape, "drill", "a shape", id)?,
            line: luau::text(&shape, "line", "a shape", id)?,
        });
    }
    Ok(held)
}

/// The two escape hatches L1 has no carve-out for. A `changed`-gated
/// run may move the machine on a second apply (C01-03) and a `once`
/// keeps a marker (C05-30); L1 reads neither, so a scenario declaring
/// one would be judged by a law stricter than its rows.
const UNCARVED: [&str; 2] = ["niwa.run", "niwa.once"];

/// What opens a command a config hands to the shell.
const EXEC: &str = "exec(";

/// The two ways a shell builds a command out of another command's
/// output. Reading one means reading a second command inside the
/// first, and the guard refuses instead. No config the drills carry
/// needs one, and a refusal costs less than a reader that could be
/// wrong.
const SUBSTITUTIONS: [&str; 2] = ["$(", "`"];

/// The words that run another program and stand where that program's
/// name would be. A guard that stopped at one of these would read
/// `env` where the shell reads what follows it.
const WRAPPERS: [&str; 8] = [
    "env", "command", "nohup", "sudo", "xargs", "time", "nice", "exec",
];

/// The first refusal this scenario's configs earn, if any.
///
/// `tools` names every tool the machine plants a shim for. A contract
/// file that holds only knobs plants nothing, so nothing a user
/// command names can be mistaken for a call niwa made through it.
pub fn unsound<'a>(steps: &[Step], tools: impl Iterator<Item = &'a str>) -> Option<Trouble> {
    let tools: Vec<&str> = tools.collect();
    steps.iter().find_map(|step| match step {
        Step::Config(source) => refused(source, &tools),
        Step::Run { .. }
        | Step::Sh(_)
        | Step::File { .. }
        | Step::Text { .. }
        | Step::Tree { .. }
        | Step::Mode { .. }
        | Step::Calls { .. } => None,
    })
}

pub fn refused(source: &str, tools: &[&str]) -> Option<Trouble> {
    if let Some(declared) = UNCARVED.iter().find(|held| source.contains(**held)) {
        return Some(Trouble {
            happened: format!("the config declares {declared}"),
            expected: "L1 carves out neither a run nor a once, so no scenario declares one"
                .to_string(),
            seen: None,
            next: Some(
                "read the carve-out from the call ledger, then take this refusal out".to_string(),
            ),
        });
    }
    for command in commands(source) {
        let Some(command) = command else {
            return Some(Trouble::plain(
                "a command reaches exec through something this file does not spell out".to_string(),
                "every command a config hands to exec is written out where the guard reads it"
                    .to_string(),
            ));
        };
        if let Some(construct) = SUBSTITUTIONS
            .into_iter()
            .find(|held| command.contains(held))
        {
            return Some(Trouble {
                happened: format!("the command `{command}` holds {construct}"),
                expected: "a command substitution runs a command of its own, and this guard reads the words a shell runs, not the ones it builds".to_string(),
                seen: None,
                next: Some(
                    "write the command without a substitution, or teach the guard to read one"
                        .to_string(),
                ),
            });
        }
        if let Some(named) = leading(command).find(|word| tools.contains(word)) {
            return Some(Trouble {
                happened: format!("the command `{command}` names {named}"),
                expected: "a user command may not name an inventoried tool; the ledger cannot tell that call from niwa's".to_string(),
                seen: None,
                next: Some(format!(
                    "give {named} a PATH segment of its own on the machine, or write the command with a tool nothing inventories"
                )),
            });
        }
    }
    None
}

/// Every command a config hands to the shell: the text inside each
/// `exec(...)`.
///
/// A command the file does not spell out comes back as nothing. A
/// guard that cannot read a command cannot vouch for it, and the
/// caller refuses rather than passing over it.
fn commands(source: &str) -> Vec<Option<&str>> {
    let mut found = Vec::new();
    let mut rest = source;
    // Every turn drops at least the five characters of `exec(`, so
    // the scan always ends.
    while let Some(at) = rest.find(EXEC) {
        rest = &rest[at + EXEC.len()..];
        let opened = rest.trim_start();
        let Some(quote) = opened.chars().next().filter(|held| "\"'`".contains(*held)) else {
            found.push(None);
            continue;
        };
        let inside = &opened[quote.len_utf8()..];
        if let Some(close) = closing(inside, quote) {
            found.push(Some(&inside[..close]));
            rest = &inside[close..];
        } else {
            found.push(None);
            rest = inside;
        }
    }
    found
}

/// Where the quote that opened this string closes it. A backslash
/// takes the character after it out of the reckoning, which is what
/// all three of Luau's string forms do with one.
fn closing(inside: &str, quote: char) -> Option<usize> {
    let mut held = inside.char_indices();
    while let Some((at, character)) = held.next() {
        if character == '\\' {
            held.next();
        } else if character == quote {
            return Some(at);
        }
    }
    None
}

/// The name in command position of each command this text holds.
///
/// A shell starts another command at every `;`, `&&`, `||`, `|` and
/// newline, and the guard reads each one. The caller has already
/// refused a substitution, so every command here is one the shell runs
/// as written.
fn leading(command: &str) -> impl Iterator<Item = &str> {
    command
        .split([';', '&', '|', '\n'])
        .filter_map(|piece| named(piece.split_ascii_whitespace()))
}

/// The program one command runs, past everything a shell reads before
/// it.
///
/// A command may set variables for itself, and it may hand itself to a
/// wrapper that runs the real program. What comes back is the last
/// path component of the first word that is neither. That component is
/// the name PATH resolves and the name a shim answers for, so a
/// machine reaches `/opt/homebrew/bin/brew` and plain `brew` the same
/// way.
fn named<'a>(words: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut wrapped = false;
    for word in words {
        if assigns(word) {
            continue;
        }
        // A wrapper's own options stand between it and the program it
        // runs, so a word that looks like one is stepped over too.
        if wrapped && word.starts_with('-') {
            continue;
        }
        let name = word.rsplit_once('/').map_or(word, |(_, last)| last);
        if WRAPPERS.contains(&name) {
            wrapped = true;
            continue;
        }
        return Some(name);
    }
    None
}

/// Is this `NAME=value`? A word of that shape before a command sets a
/// variable for that command alone, and the program is the word after
/// it.
fn assigns(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    name.starts_with(|held: char| held.is_ascii_alphabetic() || held == '_')
        && name
            .chars()
            .all(|held| held.is_ascii_alphanumeric() || held == '_')
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// The repository root, as `main.rs` fixes it.
    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    const TOOLS: [&str; 2] = ["brew", "git"];

    /// Freeze: every shape written down here names a drill still in
    /// the tree. A shape no drill produces any more would excuse
    /// nothing, and would let a real one slip past the harvest check
    /// behind it.
    #[test]
    fn every_exempt_shape_names_a_drill_that_is_still_here() {
        let root = std::path::Path::new(REPO);
        let shapes = load(&root.join(LIST)).ok().unwrap();
        assert!(!shapes.is_empty());
        for shape in shapes {
            assert!(
                root.join("drills")
                    .join(format!("{}.sh", shape.drill))
                    .is_file(),
                "{} names {}, which is not in drills/",
                shape.tool,
                shape.drill
            );
            assert!(
                !shape.line.is_empty(),
                "{} names no config line",
                shape.tool
            );
        }
    }

    fn refusal(source: &str) -> Trouble {
        unsound(&[Step::Config(source.to_string())], TOOLS.iter().copied()).unwrap()
    }

    fn sound(source: &str) -> bool {
        unsound(&[Step::Config(source.to_string())], TOOLS.iter().copied()).is_none()
    }

    /// The interior tools a custom kind's handlers reach. None is
    /// inventoried, so each resolves past the shims to the real one.
    #[test]
    fn a_command_naming_no_inventoried_tool_is_sound() {
        assert!(sound(r#"read.exec("test -f $HOME/markers/alpha")"#));
        assert!(sound(
            "act.exec(`mkdir -p $HOME/markers && touch $HOME/markers/{spec.name}`)"
        ));
        assert!(sound(r#"read.exec("cat $HOME/register 2>/dev/null")"#));
        assert!(sound(r#"act.exec("echo omega >>$HOME/register")"#));
    }

    /// The whole point of the guard: a call niwa's own ledger would
    /// hold with nothing to tell it from a call niwa made.
    #[test]
    fn a_command_naming_an_inventoried_tool_is_refused() {
        let trouble = refusal(r#"act.exec("brew install jq")"#);
        assert_eq!(trouble.happened, "the command `brew install jq` names brew");
        assert!(
            trouble
                .expected
                .contains("cannot tell that call from niwa's"),
            "{}",
            trouble.expected
        );
    }

    /// A shell runs one command per separator, and the guard reads
    /// every command position, not only the first.
    #[test]
    fn a_tool_named_past_the_first_command_is_refused_too() {
        assert_eq!(
            refusal(r#"act.exec("mkdir -p $HOME/x && brew install jq")"#).happened,
            "the command `mkdir -p $HOME/x && brew install jq` names brew"
        );
        assert_eq!(
            refusal(r#"read.exec("echo one | git rev-parse HEAD")"#).happened,
            "the command `echo one | git rev-parse HEAD` names git"
        );
    }

    /// A package called `brew-something` is not brew, and a redirect
    /// is not a command.
    #[test]
    fn a_word_that_is_not_the_tool_is_left_alone() {
        assert!(sound(r#"act.exec("touch $HOME/brewery")"#));
        assert!(sound(r#"read.exec("cat $HOME/git 2>/dev/null")"#));
    }

    /// Every way of writing brew that a shell still resolves to brew:
    /// behind a wrapper, behind a variable the command sets for
    /// itself, and spelled as a path. All three reach the same shim.
    #[test]
    fn a_tool_reached_past_a_wrapper_or_a_path_is_refused() {
        for command in [
            "env brew install jq",
            "env -i brew install jq",
            "HOMEBREW_NO_AUTO_UPDATE=1 brew install jq",
            "sudo brew install jq",
            "$HOME/../bin/brew install jq",
            "/opt/homebrew/bin/brew install jq",
        ] {
            let source = format!("act.exec(\"{command}\")");
            assert_eq!(
                refusal(&source).happened,
                format!("the command `{command}` names brew"),
            );
        }
    }

    /// A substitution holds a second command, and this guard reads the
    /// words a shell runs rather than the ones it builds.
    #[test]
    fn a_command_substitution_is_refused_by_name() {
        let trouble = refusal(r#"read.exec("echo $(brew --prefix)")"#);
        assert_eq!(
            trouble.happened,
            "the command `echo $(brew --prefix)` holds $("
        );
        assert_eq!(
            refusal(r#"read.exec("echo `brew --prefix`")"#).happened,
            "the command `echo `brew --prefix`` holds `"
        );
    }

    /// A wrapper nothing follows names no program, and a word that
    /// only looks like an assignment is still the program.
    #[test]
    fn a_command_with_nothing_past_the_wrappers_names_nothing() {
        assert!(sound(r#"act.exec("env")"#));
        assert!(sound(r#"act.exec("./9lives=x")"#));
    }

    /// L1 reads neither row, so the absence of a run and a once is a
    /// gate rather than a hope.
    #[test]
    fn a_config_declaring_run_or_once_is_refused() {
        assert_eq!(
            refusal("niwa.run(\"date\", {})").happened,
            "the config declares niwa.run"
        );
        assert_eq!(
            refusal("niwa.once(\"date\", {})").happened,
            "the config declares niwa.once"
        );
    }

    /// A command built at runtime is a command the guard cannot read,
    /// and an unread command is refused rather than passed over.
    #[test]
    fn a_command_the_file_does_not_spell_out_is_refused() {
        let trouble = refusal("local held = \"brew install jq\"\nact.exec(held)");
        assert!(
            trouble.happened.contains("does not spell out"),
            "{}",
            trouble.happened
        );
    }

    /// A quote the string escapes does not end it, so the guard reads
    /// the whole command and not the head of it.
    #[test]
    fn an_escaped_quote_does_not_end_the_command() {
        assert_eq!(
            refusal(r#"act.exec("echo \"one\"; brew install jq")"#).happened,
            r#"the command `echo \"one\"; brew install jq` names brew"#
        );
    }

    /// Only a config is scanned. Everything else a scenario does is
    /// the runner's own hand, and the hand has its own mark.
    #[test]
    fn a_step_that_is_not_a_config_is_not_scanned() {
        assert!(
            unsound(
                &[Step::Sh("brew install jq".to_string())],
                TOOLS.iter().copied()
            )
            .is_none()
        );
    }
}
