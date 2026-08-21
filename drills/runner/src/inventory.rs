//! The compiled contracts: what the runner writes onto a machine and
//! what the shim reads back there.
//!
//! Both binaries hold this file, so the shape a scenario runs against
//! is written once. The runner compiles `drills/contracts/*.luau`
//! into it; the shim never sees Luau at all.

use serde::{Deserialize, Serialize};

/// A harvest machine's control file. Its presence is what puts the
/// shim in record mode: there is no inventory to answer from yet, so
/// every call is written down and passed on to the real tool.
#[derive(Serialize, Deserialize)]
pub struct Record {
    /// The binary the wrapper hands the run to.
    pub niwa: String,
    /// The shim itself, named so the wrapper links to a path that
    /// outlives any copy of the shim a drill makes and deletes.
    pub shim: String,
}

/// One invocation the contracts did not hold.
///
/// The shim is niwa's grandchild and cannot fail a scenario itself,
/// so it writes the refusal here and exits 121. The runner reads the
/// file after every step, which is what makes the attribution exact.
#[derive(Serialize, Deserialize)]
pub struct Violation {
    pub tool: String,
    pub argv: Vec<String>,
    pub happened: String,
}

/// Every tool a machine answers for.
#[derive(Serialize, Deserialize)]
pub struct Inventory {
    pub tools: Vec<Tool>,
}

/// One tool, and every invocation of it niwa is allowed to make.
#[derive(Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub entries: Vec<Entry>,
}

/// One invocation shape, and the answer it gets.
#[derive(Serialize, Deserialize)]
pub struct Entry {
    /// The entry's own name, so a report can point at one line of one
    /// contract file rather than at the file.
    pub name: String,
    /// `path:symbol`: the niwa code that makes this call. A cite that
    /// no longer resolves is a red gate, which is what keeps the
    /// inventory a description of niwa and not a wish.
    pub cite: String,
    /// The arguments after the tool's own name.
    pub argv: Vec<Word>,
    pub respond: Respond,
}

/// One word of an invocation shape.
#[derive(Serialize, Deserialize)]
pub enum Word {
    /// Matched exactly, at its own position.
    Literal(String),
    /// Binds one word.
    One { label: String, kind: Kind },
    /// Binds the rest, and there must be at least one. Legal only as
    /// the last word of a shape.
    Rest { label: String, kind: Kind },
}

/// What a placeholder may bind.
#[derive(Serialize, Deserialize, Clone, Copy)]
pub enum Kind {
    /// One word, whatever it says.
    Any,
    /// A package name. It never leads with a dash, which is what
    /// tells `brew install {names}` apart from `brew install --cask
    /// {names}`, and it holds no whitespace, because one word of an
    /// argv is one package. A slash is a name's own business: a
    /// tap qualifies a formula as `homebrew/core/jq`, and mise names
    /// a backend release as `ubi:owner/repo`.
    Name,
}

impl Kind {
    fn fits(self, word: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Name => {
                !word.is_empty() && !word.starts_with('-') && !word.chars().any(char::is_whitespace)
            }
        }
    }
}

impl Entry {
    /// Does this entry hold that invocation? Literals match exactly
    /// and positionally; a placeholder binds a word its kind fits.
    ///
    /// A word a placeholder's kind refuses is a word this entry does
    /// not hold, not a failure of its own: another entry may hold it,
    /// and an invocation no entry holds is the refusal.
    pub fn holds(&self, args: &[String]) -> bool {
        let mut given = args.iter();
        for word in &self.argv {
            match word {
                Word::Literal(text) => {
                    if given.next() != Some(text) {
                        return false;
                    }
                }
                Word::One { kind, .. } => {
                    if !given.next().is_some_and(|held| kind.fits(held)) {
                        return false;
                    }
                }
                Word::Rest { kind, .. } => {
                    let rest: Vec<&String> = given.by_ref().collect();
                    return !rest.is_empty() && rest.iter().all(|held| kind.fits(held));
                }
            }
        }
        given.next().is_none()
    }
}

/// What the tool says and what it exits with.
#[derive(Serialize, Deserialize)]
pub struct Respond {
    pub exit: u8,
    pub stdout: String,
    pub stderr: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(kind: Kind) -> Entry {
        Entry {
            name: "install-formulae".to_string(),
            cite: "src/brew.rs:install".to_string(),
            argv: vec![
                Word::Literal("install".to_string()),
                Word::Rest {
                    label: "formulae".to_string(),
                    kind,
                },
            ],
            respond: Respond {
                exit: 0,
                stdout: String::new(),
                stderr: String::new(),
            },
        }
    }

    fn words(spelled: &[&str]) -> Vec<String> {
        spelled.iter().map(ToString::to_string).collect()
    }

    /// A tap qualifies a formula, and a mise request names a backend
    /// and a repository. Both are names, and both hold a slash.
    #[test]
    fn a_name_may_be_qualified() {
        let entry = install(Kind::Name);
        assert!(entry.holds(&words(&["install", "homebrew/core/jq"])));
        assert!(entry.holds(&words(&["install", "ubi:owner/repo"])));
    }

    /// The leading dash is the whole job of the kind: it is what tells
    /// `brew install {names}` from `brew install --cask {names}`.
    #[test]
    fn a_name_never_leads_with_a_dash() {
        let entry = install(Kind::Name);
        assert!(!entry.holds(&words(&["install", "--cask", "ghostty"])));
        assert!(entry.holds(&words(&["install", "ghostty"])));
    }
}
