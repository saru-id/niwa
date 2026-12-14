//! The shell reading two guards share: the wrappers a program hides
//! behind, the assignments that stand before it, and the walk from a
//! command's first words to the name it runs.
//!
//! `guard.rs` reads the commands a config hands to `exec`; `harvest.rs`
//! reads the commands `install.sh` runs. Both must find the program a
//! command names past the words a shell reads first, and both resolve a
//! path to the name a shim answers for. What a shell shares across the
//! two lives here. Each guard keeps its own extra rules at its own call
//! site: one refuses a word it cannot read, the other steps over a word
//! it knows the installer never spawns.

/// The words that run another program and stand where that program's
/// name would be. A guard that stopped at one of these would read `env`
/// where the shell reads what follows it.
///
/// This is the union both guards need. `xargs`, `time` and `nice` reach
/// a program the way `env` and `sudo` do, and so do `arch`,
/// `caffeinate`, `script` and `builtin`. A name missing here is a
/// program a guard reads as a wrapper's argument instead of the program
/// it is.
pub const WRAPPERS: [&str; 12] = [
    "env",
    "command",
    "nohup",
    "sudo",
    "xargs",
    "time",
    "nice",
    "exec",
    "arch",
    "caffeinate",
    "script",
    "builtin",
];

/// Is this `NAME=value`? A word of that shape before a command sets a
/// variable for that command alone, and the program is the word after
/// it.
pub fn assigns(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && name.starts_with(|held: char| held.is_ascii_alphabetic() || held == '_')
        && name
            .chars()
            .all(|held| held.is_ascii_alphanumeric() || held == '_')
}

/// A word resolved to what PATH resolves and a shim answers for: the
/// last path component. A machine reaches `/opt/homebrew/bin/brew` and
/// plain `brew` the same way.
pub fn resolved(word: &str) -> &str {
    word.rsplit_once('/').map_or(word, |(_, last)| last)
}

/// How a caller reads one word a shell places before a command's
/// program name.
pub enum Reading {
    /// A word a shell reads but does not run as a program: a redirect,
    /// an option, a keyword. The walk steps over it.
    Before,
    /// A word that ends the walk with no program named: a shell builtin,
    /// or a name the caller cannot resolve.
    Stops,
    /// A word that stands where the program's name does. It is the
    /// program unless it is a wrapper, in which case the walk reads on.
    Program,
}

/// The word that names the program a command runs, past the words a
/// shell reads before it, and the first wrapper the walk stepped over
/// on the way.
///
/// Variable assignments and wrappers with their own options are always
/// stepped over. Everything else the caller classifies through `read`.
/// The returned word is the program as the command wrote it, not yet
/// resolved to its last component: a caller that must judge the raw word
/// still can. None means the command reaches no program.
///
/// The program past a wrapper is a guess. An option can take an
/// argument, as `nice -n 5` does, and the walk reads that argument as
/// the program. So the wrapper comes back too, for a caller that must
/// not guess.
pub fn program<'a>(
    words: impl Iterator<Item = &'a str>,
    read: impl Fn(&str) -> Reading,
) -> (Option<&'a str>, Option<&'a str>) {
    let mut wrapper = None;
    for word in words {
        if assigns(word) {
            continue;
        }
        // A wrapper's own options stand between it and the program it
        // runs, so a word that looks like one is stepped over too.
        if wrapper.is_some() && word.starts_with('-') {
            continue;
        }
        match read(word) {
            Reading::Before => {}
            Reading::Stops => return (None, wrapper),
            Reading::Program => {
                if !WRAPPERS.contains(&resolved(word)) {
                    return (Some(word), wrapper);
                }
                wrapper = wrapper.or(Some(word));
            }
        }
    }
    (None, wrapper)
}
