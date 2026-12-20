//! The `/bin/sh -c` interior, and the guard that reads it.
//!
//! A command a config hands to `exec` or `niwa.run` reaches its tools
//! the way a shell does. `src/exec.rs` spawns `/bin/sh` by absolute
//! path for a `run`, and `src/api/custom.rs` does the same for a custom
//! kind's `exec`, so the shell itself never reaches a shim, and every
//! bare name inside it resolves on PATH. A machine's PATH leads with
//! the directory of shims, and a machine plants one shim per
//! inventoried tool, so a tool nothing inventories resolves past that
//! directory to the real `/usr/bin` or `/bin`. That is the shape of the
//! machine, not a rule anything enforces.
//!
//! A user command naming a tool niwa spawns would reach a shim, and the
//! ledger would hold that call beside the ones niwa made with nothing
//! to tell them apart. So a scenario whose config names one is refused
//! before its machine is built.
//!
//! An interior contract inventories a tool a config asked for and niwa
//! never spawns, so a shim answers it and the ledger holds what the
//! config's command asked. A user command may name such a tool by its
//! bare name: no call niwa makes could be mistaken for it. Only the bare
//! name resolves to the shim, so the guard refuses a path to the tool, a
//! command that names PATH, and `hash`.
//!
//! A wrapper runs some word after it, and its options can take
//! arguments, so the guard cannot know which. After a wrapper, every
//! word that names an inventoried tool is refused. Some honest commands
//! are refused this way by design, `command -v` among them, and
//! `docs/testing.md` lists them with what to write instead.
//!
//! The guard catches a mistake in a scenario's config. It is not a
//! sandbox: a scenario is code, and its author can get round it on
//! purpose. It does not read what a shell launcher inside the command
//! runs (`sh -c`, `eval`, `.` or `source` of a file), a word that a
//! program the guard does not know as a wrapper runs (`find -exec`,
//! `trap`), a link laid under another name, a variable that holds the
//! name PATH, or a separator a Luau escape hides. These are left to a
//! maintainer's review, and `docs/testing.md` lists them.

use std::borrow::Cow;

use crate::report::{Origin, Trouble};
use crate::scenario::Step;

/// The four ways a shell runs one command inside another: two that
/// build a command from another's output, two that run one as a `<`/`>`
/// argument. Reading any of them means reading a second command inside
/// the first, and the guard refuses instead. No config the drills carry
/// needs one, and a refusal costs less than a reader that could be
/// wrong.
const SUBSTITUTIONS: [&str; 4] = ["$(", "`", "<(", ">("];

/// The first refusal this scenario's configs earn, if any.
///
/// `spawned` names every tool niwa spawns itself, and `interior` every
/// tool a machine plants a shim for that a config asks for instead. A
/// contract file that holds only knobs plants nothing, so nothing a
/// user command names can be mistaken for a call niwa made through it.
pub fn unsound(steps: &[Step], spawned: &[&str], interior: &[&str]) -> Option<Trouble> {
    steps.iter().find_map(|step| match step {
        Step::Config(source) => refused(source, spawned, interior),
        // A fixture is a whole config tree, and niwa reads every module
        // in it, so every `.luau` file in it is read here.
        Step::Fixture(name) => match crate::scenario::fixture(name) {
            Ok(files) => files
                .iter()
                .filter(|(path, _)| path.extension().is_some_and(|held| held == "luau"))
                .find_map(|(_, source)| refused(source, spawned, interior)),
            Err(happened) => Some(Trouble::plain(
                happened,
                format!(
                    "given.fixture lays a config tree from {}",
                    crate::scenario::FIXTURES
                ),
            )),
        },
        _ => None,
    })
}

pub fn refused(source: &str, spawned: &[&str], interior: &[&str]) -> Option<Trouble> {
    for reached in reaches(source) {
        let (written, command) = match reached {
            Reached::Command { written, read } => (written, read),
            Reached::Unread => {
                return Some(Trouble::plain(
                    "a config reaches exec or run through something this file does not spell out"
                        .to_string(),
                    "the guard reads a command only when one string literal is the whole argument, with no interpolation where a program's name goes"
                        .to_string(),
                ));
            }
        };
        if let Some(construct) = SUBSTITUTIONS
            .into_iter()
            .find(|held| command.contains(held))
        {
            return Some(Trouble {
                origin: Origin::Niwa,
                happened: format!("the command `{written}` holds {construct}"),
                expected: "a command substitution runs a command of its own, and this guard reads the words a shell runs, not the ones it builds".to_string(),
                seen: None,
                next: Some(
                    "write the command without a substitution, or teach the guard to read one"
                        .to_string(),
                ),
            });
        }
        // A command that sets PATH, or takes it away, finds its tools
        // somewhere other than the machine's PATH, which leads with the
        // shims. Every word is read, so an assignment behind a wrapper
        // or after `export` is read as well as one in front, and each
        // word is read with its quotes taken off, as the shell reads it:
        // `PA''TH=` sets PATH too. `unset PATH`, `read PATH` and `for
        // PATH in` change it with no `=`, so the bare word is refused as
        // well, and a command that only reads PATH by that word is
        // refused with them.
        if split_commands(&command)
            .into_iter()
            .flat_map(shell_words)
            .any(|word| word == "PATH" || word.starts_with("PATH="))
        {
            return Some(Trouble {
                origin: Origin::Niwa,
                happened: format!("the command `{written}` names PATH"),
                expected: "a command finds its tools on the machine's PATH, which leads with the shims; another PATH reaches the real tools behind them".to_string(),
                seen: None,
                next: Some("write the command without naming PATH".to_string()),
            });
        }
        for piece in split_commands(&command) {
            let (program, wrapper) = program_word(piece);
            if let Some(trouble) = program.and_then(|word| judged(written, word, spawned, interior))
            {
                return Some(trouble);
            }
            // The walk's program past a wrapper is a guess, so every
            // word after a wrapper is judged as if the wrapper ran it.
            let Some(wrapper) = wrapper else {
                continue;
            };
            for word in shell_words(piece) {
                let named = crate::shell::resolved(&word);
                if spawned.contains(&named) {
                    return Some(names_spawned(written, named));
                }
                if interior.contains(&named) {
                    return Some(Trouble {
                        origin: Origin::Niwa,
                        happened: format!(
                            "the command `{written}` hands {named} to `{wrapper}`"
                        ),
                        expected: "a wrapper may run any word after it, and may look for it on a PATH of its own, so the guard cannot know whether the shim answers".to_string(),
                        seen: None,
                        next: Some(format!(
                            "write {named} as the command's own program, with no wrapper before it"
                        )),
                    });
                }
            }
        }
    }
    None
}

/// The refusal a word in a command position earns, if any.
fn judged(written: &str, word: &str, spawned: &[&str], interior: &[&str]) -> Option<Trouble> {
    // A path spells its tool in its last component whatever an
    // expansion ahead of it holds, so a named tool is caught before
    // the word is judged unreadable.
    let named = crate::shell::resolved(word);
    if spawned.contains(&named) {
        return Some(names_spawned(written, named));
    }
    // Only the bare name resolves on PATH, and so to the shim. A path
    // runs the real tool, which no contract answers for.
    if interior.contains(&named) && word != named {
        return Some(Trouble {
            origin: Origin::Niwa,
            happened: format!("the command `{written}` runs {named} as `{word}`"),
            expected: format!(
                "a config reaches {named} by its bare name, which resolves to the shim; a path reaches the real one"
            ),
            seen: None,
            next: Some(format!("write {named} as its bare name")),
        });
    }
    // `hash -p` binds a name to a path, and a bare name after it
    // reaches that path rather than the shim.
    if named == "hash" {
        return Some(Trouble {
            origin: Origin::Niwa,
            happened: format!("the command `{written}` runs hash"),
            expected: "hash binds a name to a path of its choosing, so a bare name after it reaches that path and not the shim".to_string(),
            seen: None,
            next: Some("write the command without hash".to_string()),
        });
    }
    if !bare(named) {
        return Some(Trouble {
            origin: Origin::Niwa,
            happened: format!("the command `{written}` runs `{word}` where a program's name goes"),
            expected: "a command position resolves to a plain bare name, or the guard cannot know which program the shell runs: a quote, an escape or an expansion hides it".to_string(),
            seen: None,
            next: Some(
                "write the command's program as a plain name, or write the command with a tool nothing inventories".to_string(),
            ),
        });
    }
    None
}

/// The refusal for a command that names a tool niwa spawns.
fn names_spawned(written: &str, named: &str) -> Trouble {
    Trouble {
        origin: Origin::Niwa,
        happened: format!("the command `{written}` names {named}"),
        expected: "a user command may not name a tool niwa spawns; the ledger cannot tell that call from niwa's".to_string(),
        seen: None,
        next: Some(format!(
            "give {named} a PATH segment of its own on the machine, or write the command with a tool niwa does not spawn"
        )),
    }
}

/// One `exec` or `run` a config reaches, with the command it runs when
/// the guard can read one.
enum Reached<'a> {
    /// A command the guard read whole: as the file writes it, and as
    /// the guard reads it, with each interpolation in a backtick
    /// literal read as an expansion.
    Command {
        written: &'a str,
        read: Cow<'a, str>,
    },
    /// A call the guard could not read a command from. The argument is
    /// not a string literal, or text is joined to the literal, or an
    /// interpolation stands where a program's name goes. A Luau string
    /// call, `read.exec "cmd"`, is unread too: it reaches the same code
    /// with no parenthesis for the scan to find.
    Unread,
}

/// The identifiers a config hands a shell command to: `read.exec` and
/// `act.exec` in a custom kind, and `niwa.run`. A `niwa.once` runs no
/// command of its own; what its body runs arrives through a `run`.
const CALLS: [&str; 2] = ["exec", "run"];

/// Every `exec` and `run` a config reaches, in source order, with the
/// command it runs when the guard can read one.
///
/// The scan reads either identifier where it stands as a name in the
/// code, so one written inside a string or named in a comment is passed
/// over. A call the identifier reaches any way other than one string
/// literal in parentheses comes back unread, and the caller refuses
/// rather than vouch for a command it never saw. A call that never
/// writes the identifier as a name is not reached at all: `niwa["run"]`
/// spells it inside a string.
fn reaches(source: &str) -> Vec<Reached<'_>> {
    let mut found = Vec::new();
    let bytes = source.as_bytes();
    let mut at = 0;
    while at < source.len() {
        // A comment and a string are text: an `exec` inside one is not
        // a call, so both are stepped over whole.
        if source[at..].starts_with("--") {
            at = past_comment(source, at);
            continue;
        }
        if let Some(next) = past_string(source, at) {
            at = next;
            continue;
        }
        if let Some(call) = CALLS.into_iter().find(|call| {
            source[at..].starts_with(call)
                && !before_is_identifier(source, at)
                && !is_identifier_byte(bytes.get(at + call.len()).copied())
        }) {
            let after = at + call.len();
            let rest = source[after..].trim_start();
            found.push(rest.strip_prefix('(').map_or(Reached::Unread, read_call));
            at = after;
            continue;
        }
        at += char_len(source, at);
    }
    found
}

/// The command a parenthesized `exec(...)` runs, read from the string
/// literal that opens it.
///
/// The literal must be the whole argument, so a `,` or the closing `)`
/// follows it. Anything else, `..` for example, joins text to the
/// command at runtime, and the command is unread. In a backtick
/// literal an interpolation is text the file does not spell out either,
/// so one where a program's name goes makes the command unread too.
fn read_call(inside: &str) -> Reached<'_> {
    let opened = inside.trim_start();
    let Some(quote) = opened.chars().next().filter(|held| "\"'`".contains(*held)) else {
        return Reached::Unread;
    };
    let body = &opened[quote.len_utf8()..];
    let Some(close) = closing(body, quote) else {
        return Reached::Unread;
    };
    if !body[close + quote.len_utf8()..]
        .trim_start()
        .starts_with([',', ')'])
    {
        return Reached::Unread;
    }
    let written = &body[..close];
    if quote != '`' {
        return Reached::Command {
            written,
            read: Cow::Borrowed(written),
        };
    }
    let read = interpolated(written);
    if programs(&read).flatten().any(|word| word.contains(HOLE)) {
        return Reached::Unread;
    }
    Reached::Command {
        written,
        read: Cow::Owned(read),
    }
}

/// What the guard reads an interpolation as: an expansion. That is what
/// it is to the shell, text the file does not spell out.
const HOLE: &str = "$_";

/// A backtick literal with each `{...}` interpolation read as `HOLE`.
/// A backslash keeps the character after it, so `\{` stays a brace the
/// shell receives.
fn interpolated(written: &str) -> String {
    let mut read = String::with_capacity(written.len());
    let mut characters = written.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                read.push(character);
                read.extend(characters.next());
            }
            '{' => {
                let mut depth = 1;
                for inner in characters.by_ref() {
                    match inner {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                }
                read.push_str(HOLE);
            }
            _ => read.push(character),
        }
    }
    read
}

/// The index past a comment that opens at `at`: the rest of its line,
/// or, when it opens a long bracket, the matching close.
fn past_comment(source: &str, at: usize) -> usize {
    let rest = &source[at + 2..];
    if let Some(level) = long_open(rest) {
        return past_long(source, at + 2 + level + 2, level);
    }
    rest.find('\n')
        .map_or(source.len(), |line| at + 2 + line + 1)
}

/// The index past a string literal that opens at `at`, or None when no
/// string opens there. A short string closes on its own quote; a long
/// bracket closes on a matching `]=]`.
fn past_string(source: &str, at: usize) -> Option<usize> {
    let rest = &source[at..];
    let opener = rest.chars().next()?;
    if "\"'`".contains(opener) {
        let body = &rest[opener.len_utf8()..];
        return Some(closing(body, opener).map_or(source.len(), |close| {
            at + opener.len_utf8() + close + opener.len_utf8()
        }));
    }
    let level = long_open(rest)?;
    Some(past_long(source, at + level + 2, level))
}

/// The bracket level a long string or comment opens with here, if any:
/// `[[` is level zero, `[=[` is level one, and so on.
fn long_open(rest: &str) -> Option<usize> {
    let mut chars = rest.char_indices();
    if chars.next()?.1 != '[' {
        return None;
    }
    let mut level = 0;
    for (_, character) in chars {
        match character {
            '=' => level += 1,
            '[' => return Some(level),
            _ => return None,
        }
    }
    None
}

/// The index past a long bracket whose body starts at `from`, closing
/// on `]` followed by `level` `=` and `]`. An unclosed bracket runs to
/// the end.
fn past_long(source: &str, from: usize, level: usize) -> usize {
    let close = format!("]{}]", "=".repeat(level));
    source[from..]
        .find(&close)
        .map_or(source.len(), |end| from + end + close.len())
}

/// Is the character before `at` one an identifier is made of? A `.exec`
/// is a call; an `execute` or a `myexec` is not.
fn before_is_identifier(source: &str, at: usize) -> bool {
    source[..at]
        .chars()
        .next_back()
        .is_some_and(|held| held.is_ascii_alphanumeric() || held == '_')
}

/// Is this byte one an identifier is made of?
fn is_identifier_byte(byte: Option<u8>) -> bool {
    byte.is_some_and(|held| held.is_ascii_alphanumeric() || held == b'_')
}

/// The length of the character at `at`, so the scan always advances by
/// a whole character.
fn char_len(source: &str, at: usize) -> usize {
    source[at..].chars().next().map_or(1, char::len_utf8)
}

/// Where the quote that opened this string closes it. A backslash
/// takes the character after it out of the reckoning, which is what
/// all three of Luau's short string forms do with one.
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

/// The word in each command position of this text, or None where a
/// position runs no program.
///
/// A shell starts another command at every `;`, `&&`, `||`, `|`,
/// newline, subshell `( )` and brace group `{ }`, and the guard reads
/// each one. The caller has already refused a substitution, so every
/// command here is one the shell runs as written.
fn programs(command: &str) -> impl Iterator<Item = Option<&str>> {
    split_commands(command)
        .into_iter()
        .map(|piece| program_word(piece).0)
}

/// Cut a command at every shell separator that stands outside quotes.
///
/// The separator characters — `;`, `&`, `|`, newline, subshell `( )`,
/// brace group `{ }` — start a new command only when the shell reads
/// them as operators. Inside `'...'` or `"..."` they are ordinary
/// characters of an argument: `awk '{ print $1 }'` runs `awk`, not a
/// command whose name is `'`. A naive split on the bare characters read
/// the quoted braces as a group and refused the command; this tracks
/// the quote the shell is in so it does not.
///
/// The caller has already refused substitutions, so nothing a double
/// quote could still expand changes which program a piece names; a
/// backslash outside single quotes takes the next character out of the
/// reckoning the way the shell does.
fn split_commands(command: &str) -> Vec<&str> {
    const SEPARATORS: [char; 8] = [';', '&', '|', '\n', '(', ')', '{', '}'];
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (at, character) in command.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            // A single quote is literal to its close: no escape reaches
            // inside it.
            Some('\'') => {
                if character == '\'' {
                    quote = None;
                }
            }
            Some(_) => match character {
                '\\' => escaped = true,
                '"' => quote = None,
                _ => {}
            },
            None => match character {
                '\\' => escaped = true,
                '\'' | '"' => quote = Some(character),
                separator if SEPARATORS.contains(&separator) => {
                    pieces.push(&command[start..at]);
                    start = at + separator.len_utf8();
                }
                _ => {}
            },
        }
    }
    pieces.push(&command[start..]);
    pieces
}

/// The shell's own words that a command follows: `if brew install jq;
/// then` runs brew, and the word before it is syntax. `{` and `(` are
/// separators here, so they never reach the walk. `for`, `case` and
/// `in` are not here: the word after each is a name or a list of words,
/// and reading it as a program would refuse `case "$1" in`.
const KEYWORDS: [&str; 8] = ["if", "then", "elif", "else", "while", "until", "do", "!"];

/// The word that names one command's program, past everything a shell
/// reads before it, and the first wrapper the walk stepped over.
///
/// Redirections are dropped first, so a program hidden behind `>out` is
/// still the word the walk reads. Assignments and wrappers the shared
/// walk steps over, and a keyword is stepped over here. What is left is
/// returned as written, for the caller to resolve and judge.
fn program_word(piece: &str) -> (Option<&str>, Option<&str>) {
    let words: Vec<&str> = piece.split_ascii_whitespace().collect();
    crate::shell::program(without_redirects(&words).into_iter(), keyword)
}

/// The shell's test commands. Each takes the rest of the command as a
/// condition and runs no program, so `if [ -f x ]; then` names no
/// tool. Both are spelled with a character `bare` refuses, so the walk
/// stops at one rather than judging it as a program's name.
const TESTS: [&str; 2] = ["[", "[["];

/// A keyword is a word the walk steps over, and a test command ends
/// it; every other word stands where a program's name goes.
fn keyword(word: &str) -> crate::shell::Reading {
    if KEYWORDS.contains(&word) {
        crate::shell::Reading::Before
    } else if TESTS.contains(&word) {
        crate::shell::Reading::Stops
    } else {
        crate::shell::Reading::Program
    }
}

/// A command's words the way a shell splits them: on blanks outside
/// quotes, with the quotes and escapes taken off. `""` is a word of its
/// own, and an empty one.
fn shell_words(piece: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut characters = piece.chars();
    while let Some(character) = characters.next() {
        match quote {
            Some(open) if character == open => quote = None,
            Some(_) => word.get_or_insert_default().push(character),
            None => match character {
                '\'' | '"' => {
                    quote = Some(character);
                    word.get_or_insert_default();
                }
                '\\' => word.get_or_insert_default().extend(characters.next()),
                blank if blank.is_ascii_whitespace() => words.extend(word.take()),
                _ => word.get_or_insert_default().push(character),
            },
        }
    }
    words.extend(word);
    words
}

/// Is this name one a shell passes to exec unchanged? A quote, an
/// escape, an expansion, a glob or a grouping character means the name
/// the shell runs is not the name written, and the guard refuses rather
/// than guess which program it is.
fn bare(name: &str) -> bool {
    !name.is_empty()
        && !name.contains([
            '"', '\'', '\\', '$', '`', '*', '?', '[', ']', '(', ')', '{', '}', '<', '>', '~', '!',
        ])
}

/// This command's words with its redirections dropped, so the program
/// they stand in front of is the word the walk reads. A redirection is
/// a self-contained word holding `<` or `>`, or a bare operator whose
/// target is the word after it.
fn without_redirects<'a>(words: &[&'a str]) -> Vec<&'a str> {
    let mut kept = Vec::new();
    let mut drop_next = false;
    for word in words {
        if drop_next {
            drop_next = false;
            continue;
        }
        if redirect_operator(word) {
            drop_next = true;
            continue;
        }
        if word.contains(['<', '>']) {
            continue;
        }
        kept.push(*word);
    }
    kept
}

/// Is this a bare redirection operator, whose target is the next word?
/// `2>` and `>` are; `2>&1` and `>out` carry their own target.
fn redirect_operator(word: &str) -> bool {
    let rest = word.trim_start_matches(|held: char| held.is_ascii_digit());
    matches!(rest, ">" | ">>" | "<" | "<<" | "<>")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// The repository root, as `main.rs` fixes it.
    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    const SPAWNED: [&str; 2] = ["brew", "git"];

    const INTERIOR: [&str; 3] = ["nvim", "ssh-keygen", "rustup"];

    /// What a cited line asks this tool for: the words after the
    /// program, in each command on the line whose program word is the
    /// tool's bare name. A line that only mentions the tool, as an
    /// argument of another program, asks it for nothing.
    fn asked(line: &str, tool: &str) -> Vec<Vec<String>> {
        reaches(line)
            .into_iter()
            .filter_map(|reached| match reached {
                Reached::Command { read, .. } => Some(read.into_owned()),
                Reached::Unread => None,
            })
            .flat_map(|read| {
                split_commands(&read)
                    .into_iter()
                    .filter_map(|piece| {
                        let words = shell_words(piece);
                        let held: Vec<&str> = words.iter().map(String::as_str).collect();
                        let (program, _) =
                            crate::shell::program(without_redirects(&held).into_iter(), keyword);
                        let program = program.filter(|word| *word == tool)?;
                        let at = held.iter().position(|word| std::ptr::eq(*word, program))?;
                        Some(words[at + 1..].to_vec())
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Freeze, the interior half of `every_cite_resolves`: an interior
    /// entry cites a config the drills carry, and the line it names is
    /// a command whose program word is that tool's bare name, with
    /// words after it the entry holds. A line that stopped asking for
    /// the tool, or asks it for something else, leaves an entry nothing
    /// reaches.
    #[test]
    fn every_interior_cite_is_a_command_its_entry_holds() {
        let root = std::path::Path::new(REPO);
        let contracts = crate::contract::Contracts::load(
            &root.join("drills/contracts"),
            std::path::PathBuf::new(),
        )
        .unwrap();
        let interior: Vec<_> = contracts
            .tools()
            .iter()
            .filter(|tool| tool.interior)
            .collect();
        assert!(!interior.is_empty());
        for tool in interior {
            for entry in &tool.entries {
                let (path, line) = entry.cite.split_once(':').unwrap();
                assert!(
                    path.starts_with("tests/fixtures/"),
                    "{}: {} cites {path}, which is no config the drills carry",
                    tool.name,
                    entry.name
                );
                let source = std::fs::read_to_string(root.join(path)).unwrap();
                let held = source
                    .lines()
                    .nth(line.parse::<usize>().unwrap() - 1)
                    .unwrap_or_default();
                assert!(
                    asked(held, &tool.name)
                        .iter()
                        .any(|args| entry.binds(args).is_some()),
                    "{}: {} cites {}, and that line asks {} for none of what the entry holds",
                    tool.name,
                    entry.name,
                    entry.cite,
                    tool.name
                );
            }
        }
    }

    /// A cited line holds a tool only where the tool is the program.
    #[test]
    fn a_cited_line_asks_only_the_program_it_runs() {
        assert_eq!(
            asked(
                r#"niwa.run("nvim --headless '+Lazy! sync' +qa", { creates = "~/x" })"#,
                "nvim"
            ),
            [["--headless", "+Lazy! sync", "+qa"]]
        );
        assert_eq!(
            asked(r#"niwa.run(">log nvim --headless")"#, "nvim"),
            [["--headless"]]
        );
        assert!(
            asked(
                r#"niwa.run("echo nvim --headless '+Lazy! sync' +qa")"#,
                "nvim"
            )
            .is_empty()
        );
        assert!(asked(r#"niwa.run("cat nvim")"#, "nvim").is_empty());
    }

    /// The splitter the freeze test reads a cited line with.
    #[test]
    fn a_cited_command_splits_the_way_a_shell_splits_it() {
        assert_eq!(
            shell_words(r#"ssh-keygen -N "" -f x"#),
            ["ssh-keygen", "-N", "", "-f", "x"]
        );
        assert_eq!(
            shell_words("nvim --headless '+Lazy! sync' +qa"),
            ["nvim", "--headless", "+Lazy! sync", "+qa"]
        );
    }

    fn refusal(source: &str) -> Trouble {
        unsound(&[Step::Config(source.to_string())], &SPAWNED, &INTERIOR).unwrap()
    }

    fn sound(source: &str) -> bool {
        unsound(&[Step::Config(source.to_string())], &SPAWNED, &INTERIOR).is_none()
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

    /// An interior tool reaches its shim only by its bare name. Every
    /// other spelling resolves past the shims to the real tool, so it
    /// is refused, behind a wrapper as much as in front.
    #[test]
    fn an_interior_tool_by_any_name_but_its_own_is_refused() {
        assert!(sound(r#"niwa.run("ssh-keygen -t ed25519")"#));
        for (command, word) in [
            ("/usr/bin/ssh-keygen -t ed25519", "/usr/bin/ssh-keygen"),
            ("./ssh-keygen -t ed25519", "./ssh-keygen"),
            ("$HOME/bin/nvim --headless", "$HOME/bin/nvim"),
            ("sudo /usr/bin/ssh-keygen -t ed25519", "/usr/bin/ssh-keygen"),
            (
                "echo hi && /opt/rustup/bin/rustup show",
                "/opt/rustup/bin/rustup",
            ),
        ] {
            let source = format!("niwa.run(\"{command}\")");
            let trouble = refusal(&source);
            let named = crate::shell::resolved(word);
            assert_eq!(
                trouble.happened,
                format!("the command `{command}` runs {named} as `{word}`"),
            );
            assert_eq!(
                trouble.next.as_deref(),
                Some(format!("write {named} as its bare name").as_str())
            );
        }
        let probe = "niwa.run(`/usr/bin/ssh-keygen -q -t ed25519 -N \"\" -f {niwa.home}/probe-key`, { unless = false })";
        assert!(refusal(probe).happened.contains("runs ssh-keygen as"));
    }

    /// A wrapper's option can take an argument, and the walk reads that
    /// argument as the program. So every word after a wrapper that
    /// names a tool niwa spawns is refused, whichever word the wrapper
    /// runs.
    #[test]
    fn a_spawned_tool_anywhere_behind_a_wrapper_is_refused() {
        for command in [
            "nice -n 5 brew install jq",
            "echo jq | xargs -I X brew install X",
            "env -u FOO brew install jq",
            "exec -a x brew install jq",
            "nohup nice -n 5 /opt/homebrew/bin/brew install jq",
            "env -u FOO 'brew' install jq",
        ] {
            let source = format!("niwa.run(\"{command}\")");
            assert_eq!(
                refusal(&source).happened,
                format!("the command `{command}` names brew"),
            );
        }
    }

    /// A wrapper may run an interior tool by any word after it, and may
    /// look for it on a PATH of its own, so an interior tool behind a
    /// wrapper is refused, bare or by path.
    #[test]
    fn an_interior_tool_behind_a_wrapper_is_refused() {
        for (command, wrapper) in [
            ("env ssh-keygen -t ed25519", "env"),
            ("env -i ssh-keygen -t ed25519", "env"),
            ("env -P /usr/bin ssh-keygen -t ed25519", "env"),
            ("command -p ssh-keygen -t ed25519", "command"),
            ("nice -n 5 /usr/bin/ssh-keygen -t ed25519", "nice"),
            ("exec -a x /usr/bin/ssh-keygen -t ed25519", "exec"),
        ] {
            let source = format!("niwa.run(\"{command}\")");
            let trouble = refusal(&source);
            assert_eq!(
                trouble.happened,
                format!("the command `{command}` hands ssh-keygen to `{wrapper}`"),
            );
            assert_eq!(
                trouble.next.as_deref(),
                Some("write ssh-keygen as the command's own program, with no wrapper before it")
            );
        }
        assert!(sound(r#"niwa.run("nice -n 5 echo ssh")"#));
    }

    /// `arch`, `caffeinate`, `script` and `builtin` each run a word
    /// after them, as `env` does. A tool behind one is refused the way
    /// it is behind any other wrapper.
    #[test]
    fn a_tool_behind_arch_caffeinate_script_or_builtin_is_refused() {
        for command in [
            "arch -arm64 brew install jq",
            "caffeinate -i brew install jq",
            "script -q /dev/null brew install jq",
            "builtin command brew install jq",
        ] {
            let source = format!("niwa.run(\"{command}\")");
            assert_eq!(
                refusal(&source).happened,
                format!("the command `{command}` names brew"),
            );
        }
        for (command, wrapper) in [
            ("arch -arm64 nvim --headless", "arch"),
            ("caffeinate -i nvim --headless", "caffeinate"),
            ("script -q /dev/null nvim --headless", "script"),
        ] {
            let source = format!("niwa.run(\"{command}\")");
            assert_eq!(
                refusal(&source).happened,
                format!("the command `{command}` hands nvim to `{wrapper}`"),
            );
        }
        let command = "builtin hash -p /usr/bin/ssh-keygen ssh-keygen; ssh-keygen";
        assert_eq!(
            refusal(&format!("niwa.run(\"{command}\")")).happened,
            format!("the command `{command}` runs hash"),
        );
    }

    /// `[` and `[[` are the shell's test commands. A condition written
    /// with one runs no tool, under `if` and `while` as much as alone,
    /// and a tool after it is still read.
    #[test]
    fn a_test_command_loads() {
        for command in [
            "if [ -f $HOME/x ]; then echo yes; fi",
            "while [ -f $HOME/x ]; do break; done",
            "if [[ -f $HOME/x ]]; then echo yes; fi",
            "[ -f $HOME/x ] && echo yes",
        ] {
            assert!(sound(&format!("niwa.run(\"{command}\")")), "{command}");
        }
        for command in [
            "[ -f $HOME/x ] && brew install jq",
            "if [ -f $HOME/x ]; then brew install jq; fi",
        ] {
            assert_eq!(
                refusal(&format!("niwa.run(\"{command}\")")).happened,
                format!("the command `{command}` names brew"),
            );
        }
    }

    /// Honest commands the guard refuses by design, beside the forms
    /// `docs/testing.md` says to write instead.
    #[test]
    fn the_honest_forms_refused_by_design_have_a_form_that_loads() {
        for (command, refused) in [
            ("command -v nvim >/dev/null", "hands nvim to `command`"),
            ("env FOO=1 nvim --headless", "hands nvim to `env`"),
            ("nohup nvim --headless", "hands nvim to `nohup`"),
            ("time nvim --headless", "hands nvim to `time`"),
            ("exec nvim --headless", "hands nvim to `exec`"),
            ("printenv PATH", "names PATH"),
        ] {
            let happened = refusal(&format!("niwa.run(\"{command}\")")).happened;
            assert_eq!(happened, format!("the command `{command}` {refused}"));
        }
        for command in [
            "nvim --headless",
            "FOO=1 nvim --headless",
            "test -x $HOME/.local/bin/nvim",
            "echo $PATH",
        ] {
            assert!(sound(&format!("niwa.run(\"{command}\")")), "{command}");
        }
    }

    /// A keyword is syntax, and the program is the word after it, in a
    /// condition as much as in a body.
    #[test]
    fn a_tool_behind_a_keyword_is_refused() {
        for command in [
            "if brew install jq; then :; fi",
            "if true; then brew install jq; fi",
            "if false; then :; elif brew install jq; then :; fi",
            "if false; then :; else brew install jq; fi",
            "while brew install jq; do break; done",
            "until brew install jq; do :; done",
            "while false; do brew install jq; done",
            "! brew install jq",
        ] {
            let source = format!("niwa.run(\"{command}\")");
            assert_eq!(
                refusal(&source).happened,
                format!("the command `{command}` names brew"),
            );
        }
        for command in [
            "if /usr/bin/ssh-keygen -t ed25519; then :; fi",
            "while /usr/bin/ssh-keygen -t ed25519; do break; done",
            "! /usr/bin/ssh-keygen -t ed25519",
        ] {
            let source = format!("niwa.run(\"{command}\")");
            assert_eq!(
                refusal(&source).happened,
                format!("the command `{command}` runs ssh-keygen as `/usr/bin/ssh-keygen`"),
            );
        }
        assert!(sound(
            r#"niwa.run("if test -f $HOME/x; then echo yes; else echo no; fi")"#
        ));
        assert!(sound(
            r#"niwa.run("for word in brew git; do echo $word; done")"#
        ));
        assert!(sound(r#"niwa.run("case $HOME in /*) echo abs;; esac")"#));
    }

    /// The shell takes quotes off a word before it reads an assignment,
    /// so a quoted PATH is PATH.
    #[test]
    fn a_quoted_path_is_still_path() {
        for (source, command) in [
            (
                "niwa.run(\"export PA''TH=/usr/bin; ssh-keygen\")",
                "export PA''TH=/usr/bin; ssh-keygen",
            ),
            (
                "niwa.run('export \"PATH\"=/usr/bin; ssh-keygen')",
                "export \"PATH\"=/usr/bin; ssh-keygen",
            ),
            (
                "niwa.run(`P\\ATH=/usr/bin ssh-keygen`)",
                "P\\ATH=/usr/bin ssh-keygen",
            ),
        ] {
            assert_eq!(
                refusal(source).happened,
                format!("the command `{command}` names PATH"),
            );
        }
    }

    /// `hash` binds a name to a path, and a bare name after it reaches
    /// that path rather than the shim.
    #[test]
    fn hash_is_refused() {
        for command in [
            "hash -p /usr/bin/ssh-keygen ssh-keygen; ssh-keygen",
            "echo hi && hash -r",
            "command hash -p /bin/echo x",
        ] {
            let source = format!("niwa.run(\"{command}\")");
            assert_eq!(
                refusal(&source).happened,
                format!("the command `{command}` runs hash"),
            );
        }
    }

    /// A command that names PATH finds its tools somewhere other than
    /// the machine's PATH, wherever the word stands.
    #[test]
    fn a_command_that_names_path_is_refused() {
        for command in [
            "PATH=/usr/bin:/bin ssh-keygen -t ed25519",
            "env PATH=/usr/bin ssh-keygen -t ed25519",
            "export PATH=/usr/bin; ssh-keygen -t ed25519",
            "PATH=/usr/bin; echo hi",
            "unset PATH; nvim --headless",
            "read PATH <$HOME/path; nvim --headless",
            "for PATH in /usr/bin; do nvim --headless; done",
        ] {
            let source = format!("niwa.run(\"{command}\")");
            assert_eq!(
                refusal(&source).happened,
                format!("the command `{command}` names PATH"),
            );
        }
        assert!(sound(r#"niwa.run("echo $PATH >$HOME/path")"#));
        assert!(sound(r#"niwa.run("MANPATH=/x man ls")"#));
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

    /// A `niwa.run` hands its command to the same shell an `exec`
    /// does, and a `once` body reaches it through a `run`, so both are
    /// read and neither is refused for being there.
    #[test]
    fn a_run_is_read_the_way_an_exec_is() {
        assert_eq!(
            refusal(r#"niwa.run("brew install jq", { creates = "~/x" })"#).happened,
            "the command `brew install jq` names brew"
        );
        assert_eq!(
            refusal("niwa.once(\"mark\", function()\n\tniwa.run(\"git init\")\nend)").happened,
            "the command `git init` names git"
        );
        assert!(sound(
            "niwa.once(\"mark\", function()\n\tniwa.run(\"echo ran >>$HOME/.log\")\nend)"
        ));
        assert!(sound("local rerun = 1; local running = rerun"));
        assert!(
            refusal("local held = \"brew install jq\"\nniwa.run(held)")
                .happened
                .contains("does not spell out")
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

    /// A literal that only begins the command leaves the rest to be
    /// built at runtime, and the guard reads the literal alone. So the
    /// literal must be the whole argument, and anything joined to it
    /// makes the command unread.
    #[test]
    fn a_command_built_past_its_first_literal_is_refused() {
        for source in [
            r#"niwa.run("" .. "brew install jq")"#,
            r#"niwa.run("echo hi" .. x)"#,
            r#"act.exec("echo " .. name, { creates = "~/x" })"#,
        ] {
            let trouble = refusal(source);
            assert!(
                trouble.happened.contains("does not spell out"),
                "{source}: {}",
                trouble.happened
            );
        }
        assert!(sound(r#"niwa.run("echo hi", { creates = "~/x" })"#));
        assert!(sound(r#"niwa.run( "echo hi" )"#));
        assert!(sound(
            r#"read.exec("rustup component list --installed").stdout"#
        ));
    }

    /// An interpolation is text the shell receives and the file does
    /// not spell out. Where a program's name goes it hides the program,
    /// so the command is unread. In an argument it hides no program,
    /// and the example fixture's own commands stay sound.
    #[test]
    fn an_interpolation_where_a_program_goes_is_refused() {
        for source in [
            "niwa.run(`{cmd}`)",
            "niwa.run(`{cmd} install jq`)",
            "act.exec(`echo hi && {cmd}`)",
            "act.exec(`{prefix}/bin/brew install jq`)",
        ] {
            let trouble = refusal(source);
            assert!(
                trouble.happened.contains("does not spell out"),
                "{source}: {}",
                trouble.happened
            );
        }
        assert!(sound("act.exec(`rustup component add {spec.name}`)"));
        assert!(sound(
            r#"niwa.run(`ssh-keygen -t ed25519 -N "" -f {niwa.home}/.ssh/id_ed25519`)"#
        ));
        assert!(sound("act.exec(`echo {brew}`)"));
        assert_eq!(
            refusal("act.exec(`echo {x}; brew install jq`)").happened,
            "the command `echo {x}; brew install jq` names brew"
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

    /// A fixture is a whole config tree, and every module in it is
    /// read. The example's own commands name the interior tools, so the
    /// tree is sound while those stay out of the list and refused the
    /// moment one is in it.
    #[test]
    fn every_module_of_a_fixture_is_read() {
        let steps = [Step::Fixture("example".to_string())];
        assert!(unsound(&steps, &SPAWNED, &INTERIOR).is_none());
        assert_eq!(
            unsound(&steps, &["nvim"], &[]).unwrap().happened,
            "the command `nvim --headless '+Lazy! sync' +qa` names nvim"
        );
        assert!(
            unsound(&[Step::Fixture("absent".to_string())], &SPAWNED, &INTERIOR)
                .unwrap()
                .happened
                .contains("absent")
        );
    }

    /// Only a config is scanned. Everything else a scenario does is
    /// the runner's own hand, and the hand has its own mark.
    #[test]
    fn a_step_that_is_not_a_config_is_not_scanned() {
        assert!(
            unsound(
                &[Step::Sh("brew install jq".to_string())],
                &SPAWNED,
                &INTERIOR
            )
            .is_none()
        );
    }

    /// A Luau string call reaches the same exec with a command the
    /// parenthesis scan never sees, so an exec written without
    /// parentheses is refused before its command is read.
    #[test]
    fn a_string_call_exec_is_refused() {
        let trouble = refusal(r#"read.exec "brew --prefix""#);
        assert!(
            trouble.happened.contains("does not spell out"),
            "{}",
            trouble.happened
        );
        assert!(
            refusal(r#"act.exec "brew install jq""#)
                .happened
                .contains("does not spell out")
        );
    }

    /// A subshell and a brace group each start a command of their own,
    /// and the tool inside one is read where it would otherwise hide.
    #[test]
    fn a_tool_inside_a_group_is_refused() {
        assert_eq!(
            refusal(r#"act.exec("(brew install jq)")"#).happened,
            "the command `(brew install jq)` names brew"
        );
        assert_eq!(
            refusal(r#"act.exec("{ brew install jq; }")"#).happened,
            "the command `{ brew install jq; }` names brew"
        );
    }

    /// A separator inside a quote is a character of an argument, not a
    /// group: `awk '{ print $1 }'` runs awk, and the quoted braces no
    /// longer split the command into a piece named `'`.
    #[test]
    fn quoted_group_characters_do_not_split_the_command() {
        assert!(sound(r#"read.exec("awk '{ print $1 }' $HOME/register")"#));
        assert!(sound(r#"act.exec("sed 's/{a}/{b}/' $HOME/register")"#));
        assert!(sound(r#"read.exec("printf '%s\n' 'a;b|c&d'")"#));
    }

    /// The quote fix does not loosen the guard: a real separator
    /// outside quotes still starts a command the walk reads, and a tool
    /// hidden past one is still refused.
    #[test]
    fn real_separators_still_split_after_the_quote_fix() {
        assert_eq!(
            refusal(r#"read.exec("echo hi; brew install jq")"#).happened,
            "the command `echo hi; brew install jq` names brew"
        );
        assert_eq!(
            refusal(r#"act.exec("echo hi && git status")"#).happened,
            "the command `echo hi && git status` names git"
        );
        assert_eq!(
            refusal(r#"act.exec("(brew install jq)")"#).happened,
            "the command `(brew install jq)` names brew"
        );
    }

    /// A redirection stands in front of the program it redirects for,
    /// and dropping it leaves the tool the command runs.
    #[test]
    fn a_tool_behind_a_redirect_is_refused() {
        assert_eq!(
            refusal(r#"act.exec(">out brew install jq")"#).happened,
            "the command `>out brew install jq` names brew"
        );
        assert_eq!(
            refusal(r#"act.exec("> out git status")"#).happened,
            "the command `> out git status` names git"
        );
    }

    /// A quoted or expanded program name is one the shell resolves and
    /// this guard cannot, so an unreadable command position is refused
    /// rather than passed over.
    #[test]
    fn an_unreadable_program_name_is_refused() {
        let trouble = refusal(r#"act.exec("'brew' install jq")"#);
        assert!(
            trouble.happened.contains("where a program's name goes"),
            "{}",
            trouble.happened
        );
        assert!(
            refusal(r#"act.exec("$TOOL install jq")"#)
                .happened
                .contains("where a program's name goes")
        );
    }

    /// A process substitution runs a command as a file argument, and
    /// the guard reads the words a shell runs rather than the ones it
    /// builds.
    #[test]
    fn a_process_substitution_is_refused() {
        assert_eq!(
            refusal(r#"read.exec("diff <(brew --prefix) x")"#).happened,
            "the command `diff <(brew --prefix) x` holds <("
        );
    }

    /// A path spells its tool in its last component whatever the
    /// expansion ahead of it holds, so a tool named through one is
    /// still caught.
    #[test]
    fn a_tool_named_through_an_expansion_is_refused() {
        assert_eq!(
            refusal(r#"act.exec("$PREFIX/bin/brew install jq")"#).happened,
            "the command `$PREFIX/bin/brew install jq` names brew"
        );
    }

    /// The word `exec` inside a command string or a comment is text,
    /// not a call, and a program nothing inventories is left alone.
    #[test]
    fn an_exec_in_a_string_or_comment_is_not_a_call() {
        assert!(sound(
            "-- reach exec later\nact.exec(\"echo running exec now\")"
        ));
    }
}
