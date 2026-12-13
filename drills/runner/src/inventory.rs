//! The compiled contracts: what the runner writes onto a machine and
//! what the shim reads back there.
//!
//! Both binaries hold this file, so the shape a scenario runs against
//! is written once. The runner compiles `drills/contracts/*.luau`
//! into it; the shim never sees Luau at all.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The wound, as four names in a machine's control directory.
///
/// `KILL` holds the number of calls the run is allowed to complete.
/// `TAKEN` holds one file per call the run has made, named by the
/// number that call took, so two shims running at once never take one
/// number. `WOUND_READY` is the shim saying it is standing at the
/// call past the last allowed one with none of its own work done;
/// `WOUND_RELEASED` is the runner letting it go, once the run it
/// froze is dead.
///
/// The freeze is what makes the wound exact. niwa cannot reach a
/// further call while a shim of its own is standing still, however
/// long the runner takes to notice, so the machine a killed run
/// leaves is the same machine every time.
pub const KILL: &str = "kill";
pub const TAKEN: &str = "kill.d";
pub const WOUND_READY: &str = "wound-ready";
pub const WOUND_RELEASED: &str = "wound-released";

/// The hand marker, in a machine's control directory. The runner
/// writes it before a step the scenario runs by its own hand and takes
/// it away before every other step, so a shim reads it to tell a call
/// the scenario made from a call niwa made. It is a file the runner
/// owns rather than a variable in the step's own environment: the step
/// carries no flag it could drop to make its calls read as niwa's.
pub const HAND: &str = "hand";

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
/// The shim is niwa's child and cannot fail a scenario itself,
/// so it writes the refusal here and exits 121. The runner reads the
/// file after every step, which is what makes the attribution exact.
#[derive(Serialize, Deserialize)]
pub struct Violation {
    pub tool: String,
    pub argv: Vec<String>,
    pub happened: String,
}

/// One line of the ordered call ledger.
///
/// The shim appends it; the runner reads it back after the last step
/// to hold every declared behavior to having fired. The line on disk
/// is the interface between the two, so both sides read this struct.
#[derive(Serialize, Deserialize)]
pub struct Call {
    pub tool: String,
    pub argv: Vec<String>,
    /// The entry that answered. A harvest has no inventory to answer
    /// from, and leaves this out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// The behavior that took this call, when the world wounded it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior: Option<String>,
    /// The step the machine was on when the call came.
    #[serde(default)]
    pub step: u32,
    pub ms: u128,
    /// Set when the argv lost words to the line cap.
    pub truncated: bool,
    /// Set when the scenario's own hand made the call rather than
    /// niwa. `expect.calls` never counts one: a step that drifts a
    /// machine is the scenario's, and reading it as niwa's would make
    /// the ledger answer for two hands at once.
    #[serde(default)]
    pub hand: bool,
}

/// Every tool a machine answers for, and the ways this scenario has
/// asked them to misbehave.
#[derive(Serialize, Deserialize)]
pub struct Inventory {
    pub tools: Vec<Tool>,
    pub behaviors: Vec<Behaving>,
}

/// One tool, and every invocation of it niwa is allowed to make.
#[derive(Serialize, Deserialize, Clone)]
pub struct Tool {
    pub name: String,
    /// Named facts the entries answer from: a version to write into a
    /// receipt, a list of names that behave differently.
    pub fixtures: BTreeMap<String, Fixture>,
    /// What this tool says when a scenario wounds it. The words live
    /// here so no scenario spells out one tool's phrasing.
    pub refusals: BTreeMap<String, Respond>,
    pub entries: Vec<Entry>,
    /// The environment variables the machines run under. Only
    /// `knobs.luau` carries any.
    pub knobs: Vec<Knob>,
    /// The real program a forwarded entry hands its call to. A call
    /// the scenario's own hand makes to this tool is handed over too,
    /// whatever its argv.
    pub forward: Option<Forward>,
    /// Set when a config asked for this tool and niwa never spawns it
    /// itself. A user command may name such a tool: niwa makes no call
    /// of its own to it, so every line the ledger holds for it is one
    /// a config's command made.
    pub interior: bool,
}

/// The real program a tool's calls are handed to, and what it is run
/// under.
#[derive(Serialize, Deserialize, Clone)]
pub struct Forward {
    /// An absolute path, so no PATH lookup can land on a shim.
    pub program: String,
    /// Set over the machine's own environment. Each value may name the
    /// machine's facts. git's keeps out the person's own config and
    /// every transport but a local file, and a hand step can still add
    /// config of its own.
    pub env: BTreeMap<String, String>,
}

/// A named fact: one word, or a list membership is tested against.
#[derive(Serialize, Deserialize, Clone)]
pub enum Fixture {
    Word(String),
    List(Vec<String>),
}

/// One environment variable a machine may set, and the niwa code that
/// reads it. The cite is held to the same freeze test the entries
/// are, so a knob nothing reads any more is a red gate.
#[derive(Serialize, Deserialize, Clone)]
pub struct Knob {
    pub name: String,
    pub cite: String,
    /// What every machine sets it to. A knob with none is set only by
    /// the scenarios that name it in their own header.
    pub value: Option<String>,
}

/// One invocation shape, and the answer it gets.
#[derive(Serialize, Deserialize, Clone)]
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
    pub answer: Answer,
}

/// How an entry answers.
#[derive(Serialize, Deserialize, Clone)]
pub enum Answer {
    /// The first clause whose condition holds speaks for the whole
    /// invocation.
    Says(Vec<Clause>),
    /// One invocation, one outcome per word the label bound, and one
    /// exit code for all of them. This is the shape a batched install
    /// takes: brew is asked once and answers about each package.
    Each {
        label: String,
        /// What cuts each word into the thing and what is asked of it.
        /// mise is told `node@lts`, and the tool and the version are
        /// two different facts about the same request.
        split: Option<String>,
        clauses: Vec<Item>,
        ok: u8,
        any_failed: u8,
    },
    /// The tool's own `forward` program answers. A call niwa makes
    /// outside a hand step still has to match the entry, so that
    /// surface stays closed and cited, but what the call says and
    /// leaves is the real program's. Under the hand marker no entry
    /// is read, even for a niwa the hand step started.
    Forward,
}

/// One conditional answer, and what answering it does to the machine.
#[derive(Serialize, Deserialize, Clone)]
pub struct Clause {
    pub when: Predicate,
    pub respond: Respond,
    pub effect: Vec<Effect>,
}

/// One item's outcome inside a batched invocation. A failed item
/// speaks on stderr and leaves nothing behind; the rest lay their
/// effects.
#[derive(Serialize, Deserialize, Clone)]
pub struct Item {
    pub when: Predicate,
    pub failed: bool,
    pub stderr: String,
    pub effect: Vec<Effect>,
}

/// The three conditions a contract may test. Growth here is reviewed
/// the way an interface change is.
#[derive(Serialize, Deserialize, Clone)]
pub enum Predicate {
    /// Always. The last clause of every list is this one.
    Otherwise,
    /// Is this word in that fixture's list?
    FixtureHolds { fixture: String, value: String },
    /// Does this path lead to something? A link counts only when what
    /// it points at stands, so a dangling link answers no. A hand step
    /// lays a marker there to put the machine in a state the tool
    /// answers for differently, and the answer reads the disk at the
    /// call.
    Laid { path: String },
}

/// What answering an entry does to the machine.
#[derive(Serialize, Deserialize, Clone)]
pub enum Effect {
    /// A real install leaves a receipt, and niwa reads the receipt
    /// rather than the installer's exit code. So does a scenario's.
    Write { path: String, content: String },
    /// The other half: an uninstall takes the receipt away. Without
    /// it an undo would leave every receipt its apply laid, and the
    /// machine after the undo would not be the machine before it.
    Remove { path: String },
}

/// One word of an invocation shape.
#[derive(Serialize, Deserialize, Clone)]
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
    pub(crate) fn fits(self, word: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Name => {
                !word.is_empty() && !word.starts_with('-') && !word.chars().any(char::is_whitespace)
            }
        }
    }
}

/// What every word of an invocation shape bound.
pub type Bindings = BTreeMap<String, Vec<String>>;

/// Does this word between braces name a fact?
///
/// One rule answers for both sides. The loader refuses a contract
/// naming a fact nothing holds, and the shim refuses a template that
/// reaches a machine still carrying one. Two rules would let a name
/// pass the gate and land in a tool's output looking like the tool
/// said it. A receipt's own JSON is braces, and nothing inside those
/// is a plain lower-case word.
pub fn names_a_fact(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|held| held.is_ascii_lowercase() || held == '_')
}

impl Entry {
    /// What this entry binds from that invocation, or nothing when it
    /// does not hold it. Literals match exactly and positionally; a
    /// placeholder binds a word its kind fits.
    ///
    /// A word a placeholder's kind refuses is a word this entry does
    /// not hold, not a failure of its own: another entry may hold it,
    /// and an invocation no entry holds is the refusal.
    pub fn binds(&self, args: &[String]) -> Option<Bindings> {
        let mut bound = Bindings::new();
        let mut given = args.iter();
        for word in &self.argv {
            match word {
                Word::Literal(text) => {
                    if given.next() != Some(text) {
                        return None;
                    }
                }
                Word::One { label, kind } => {
                    let held = given.next()?;
                    if !kind.fits(held) {
                        return None;
                    }
                    bound.insert(label.clone(), vec![held.clone()]);
                }
                Word::Rest { label, kind } => {
                    let rest: Vec<String> = given.by_ref().cloned().collect();
                    if rest.is_empty() || !rest.iter().all(|held| kind.fits(held)) {
                        return None;
                    }
                    bound.insert(label.clone(), rest);
                    return Some(bound);
                }
            }
        }
        given.next().is_none().then_some(bound)
    }
}

/// What the tool says and what it exits with.
#[derive(Serialize, Deserialize, Clone)]
pub struct Respond {
    pub exit: u8,
    pub stdout: String,
    pub stderr: String,
}

/// One scenario's wound: a behavior, the entries it covers, and the
/// one step it covers them for. That step passing is how a world
/// heals.
#[derive(Serialize, Deserialize, Clone)]
pub struct Behaving {
    pub tool: String,
    pub entries: Vec<String>,
    pub behavior: Behavior,
    pub step: u32,
}

/// The ways a tool can be wrong. Each one is a way a real machine
/// fails, and each is proved by a scenario.
#[derive(Serialize, Deserialize, Clone, Copy)]
pub enum Behavior {
    /// Answer, but take this long about it.
    Slow { ms: u64 },
    /// Refuse: another process holds the tool's own lock.
    HoldLock,
    /// Claim success, print noise, change nothing.
    Garbage,
    /// Refuse: the machine will not let this run ask.
    Deny,
    /// Never answer.
    Hang,
}

impl Behavior {
    /// The word a scenario used, written into the call ledger so the
    /// runner can hold every declared behavior to having fired.
    pub const fn spelled(self) -> &'static str {
        match self {
            Self::Slow { .. } => "slow",
            Self::HoldLock => "hold_lock",
            Self::Garbage => "garbage",
            Self::Deny => "deny",
            Self::Hang => "hang",
        }
    }

    /// The refusal in the tool's own contract this behavior speaks
    /// with, when it speaks at all.
    pub const fn refusal(self) -> Option<&'static str> {
        match self {
            Self::HoldLock => Some("locked"),
            Self::Garbage => Some("garbage"),
            Self::Deny => Some("denied"),
            Self::Slow { .. } | Self::Hang => None,
        }
    }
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
            answer: Answer::Says(Vec::new()),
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
        assert!(
            entry
                .binds(&words(&["install", "homebrew/core/jq"]))
                .is_some()
        );
        assert!(
            entry
                .binds(&words(&["install", "ubi:owner/repo"]))
                .is_some()
        );
    }

    /// The leading dash is the whole job of the kind: it is what tells
    /// `brew install {names}` from `brew install --cask {names}`.
    #[test]
    fn a_name_never_leads_with_a_dash() {
        let entry = install(Kind::Name);
        assert!(
            entry
                .binds(&words(&["install", "--cask", "ghostty"]))
                .is_none()
        );
        assert!(entry.binds(&words(&["install", "ghostty"])).is_some());
    }

    /// The words the placeholders bound are what the answer is
    /// written from, so the match hands them back.
    #[test]
    fn a_match_hands_back_what_it_bound() {
        let entry = install(Kind::Name);
        let bound = entry
            .binds(&words(&["install", "hello", "broken"]))
            .unwrap();
        assert_eq!(bound["formulae"], words(&["hello", "broken"]));
    }
}
