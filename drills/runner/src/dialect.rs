//! The two drill dialects, held to their type definitions.
//!
//! `drills/scenario.d.luau` and `drills/contract.d.luau` declare the
//! words and record shapes a scenario or a contract file may use. No
//! luau-analyze runs over `drills/`, so those declarations are checked
//! by the readers in `scenario.rs` and `contract.rs` and by nothing
//! else. This module is where the two are reconciled: the readers name
//! the keys each record accepts from the tables here, and the gate at
//! the foot of the file holds the `.d.luau` against the same tables. A
//! field a reader takes and the file forgot, or a field the file
//! declares and no reader reads, is a red test. That is the drift no
//! editor was ever going to catch.

/// Whether a record's field is required or may be left out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Required,
    Optional,
}

use Field::{Optional, Required};

/// A record shape: its type name in the `.d.luau`, and every key a
/// reader accepts with that key's optionality. Only the gate reads
/// this; the readers name their keys from the field slices directly.
#[cfg(test)]
pub struct Shape {
    pub declared: &'static str,
    pub fields: &'static [(&'static str, Field)],
}

/// The keys a `contract { … }` table carries.
pub const CONTRACT: &[(&str, Field)] = &[
    ("tool", Required),
    ("fixtures", Optional),
    ("refusals", Optional),
    ("entries", Optional),
    ("knobs", Optional),
    ("forward", Optional),
    ("interior", Optional),
];

/// The real program a tool's forwarded entries hand their calls to.
pub const FORWARD: &[(&str, Field)] = &[("program", Required), ("env", Required)];

/// One invocation shape and the answer it gets.
pub const ENTRY: &[(&str, Field)] = &[
    ("name", Required),
    ("cite", Required),
    ("argv", Required),
    ("types", Optional),
    ("respond", Optional),
    ("each", Optional),
    ("split", Optional),
    ("item", Optional),
    ("exit", Optional),
    ("forwarded", Optional),
];

/// One environment variable a machine runs niwa under.
pub const KNOB: &[(&str, Field)] = &[("name", Required), ("cite", Required), ("value", Optional)];

/// What a wounded tool says. A refusal lays no effect: it is a tool
/// speaking failure, not answering. This is `Respond` without `effect`.
pub const REFUSAL: &[(&str, Field)] = &[
    ("exit", Optional),
    ("stdout", Optional),
    ("stderr", Optional),
];

/// A whole-invocation answer.
pub const RESPOND: &[(&str, Field)] = &[
    ("exit", Optional),
    ("stdout", Optional),
    ("stderr", Optional),
    ("effect", Optional),
];

/// One conditional answer inside a list of clauses.
pub const RESPOND_CLAUSE: &[(&str, Field)] = &[
    ("when", Required),
    ("exit", Optional),
    ("stdout", Optional),
    ("stderr", Optional),
    ("effect", Optional),
];

/// One item's outcome inside a batched invocation.
pub const ITEM_CLAUSE: &[(&str, Field)] = &[
    ("when", Required),
    ("failed", Optional),
    ("stderr", Optional),
    ("effect", Optional),
];

/// The scenario header.
pub const HEADER: &[(&str, Field)] = &[
    ("name", Required),
    ("cites", Required),
    ("base", Required),
    ("only", Optional),
    ("needs", Optional),
    ("knobs", Optional),
    ("wounds", Optional),
    ("retires", Optional),
    ("residue", Optional),
    ("machines", Optional),
    ("steps", Required),
];

/// A run step's options. The reader parses a killed run and an ordinary
/// one as two shapes that share no key, since a run that never ends has
/// no exit code, no whole screen and no turns. The `.d.luau` cannot
/// spell that exclusion, so it declares the union. The gate reads the
/// union too, and the two readers split it: `RUN` for an ordinary run,
/// `RUN_KILL` for a killed one. Only the gate reads this union.
#[cfg(test)]
pub const RUN_OPTIONS: &[(&str, Field)] = &[
    ("exit", Optional),
    ("deadline", Optional),
    ("snapshot", Optional),
    ("tty", Optional),
    ("stdin", Optional),
    ("contains", Optional),
    ("lacks", Optional),
    ("kill", Optional),
];

/// The keys an ordinary run's options carry: `RUN_OPTIONS` without the
/// `kill` that stands alone.
pub const RUN: &[&str] = &[
    "exit", "deadline", "snapshot", "tty", "stdin", "contains", "lacks",
];

/// The one key a killed run carries.
pub const RUN_KILL: &[&str] = &["kill"];

/// What the installer is told.
pub const INSTALL_OPTIONS: &[(&str, Field)] = &[
    ("version", Optional),
    ("base", Optional),
    ("args", Optional),
    ("tty", Optional),
    ("exit", Optional),
    ("contains", Optional),
    ("lacks", Optional),
];

/// One check a scenario leaves behind with its shell drill.
pub const RESIDUE: &[(&str, Field)] = &[("check", Required), ("rows", Required), ("why", Required)];

/// Every record `contract.d.luau` declares, mapped to its reader's keys.
#[cfg(test)]
pub const CONTRACT_SHAPES: &[Shape] = &[
    Shape {
        declared: "Contract",
        fields: CONTRACT,
    },
    Shape {
        declared: "Entry",
        fields: ENTRY,
    },
    Shape {
        declared: "Forward",
        fields: FORWARD,
    },
    Shape {
        declared: "Knob",
        fields: KNOB,
    },
    Shape {
        declared: "Refusal",
        fields: REFUSAL,
    },
    Shape {
        declared: "Respond",
        fields: RESPOND,
    },
    Shape {
        declared: "RespondClause",
        fields: RESPOND_CLAUSE,
    },
    Shape {
        declared: "ItemClause",
        fields: ITEM_CLAUSE,
    },
];

/// Every record `scenario.d.luau` declares, mapped to its reader's keys.
#[cfg(test)]
pub const SCENARIO_SHAPES: &[Shape] = &[
    Shape {
        declared: "Header",
        fields: HEADER,
    },
    Shape {
        declared: "RunOptions",
        fields: RUN_OPTIONS,
    },
    Shape {
        declared: "InstallOptions",
        fields: INSTALL_OPTIONS,
    },
    Shape {
        declared: "Residue",
        fields: RESIDUE,
    },
];

/// The keys of a shape, in declaration order. The readers name their
/// accepted set from this, so the runtime refusal and the type
/// definition can never mean different things.
pub fn names<'a>(fields: &'a [(&'a str, Field)]) -> Vec<&'a str> {
    fields.iter().map(|(name, _)| *name).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    use mlua::{Table, Value};

    use super::{CONTRACT_SHAPES, Field, RUN, RUN_KILL, SCENARIO_SHAPES, Shape};

    fn definitions(file: &str) -> String {
        let path = Path::new(crate::REPO).join("drills").join(file);
        std::fs::read_to_string(&path).unwrap()
    }

    /// Every `export type <Name> = { … }` record in a definitions file,
    /// as a map from the type name to its fields, each with whether the
    /// field is optional. A field is one line `name: Type,`; the type
    /// is optional when it ends in `?`. Index signatures (`[number]:`)
    /// and the method-bearing assertion types are not records a reader
    /// parses key by key, so a record with one is not read here.
    fn records(source: &str) -> BTreeMap<String, Vec<(String, Field)>> {
        let mut found = BTreeMap::new();
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            let Some(rest) = line.trim_start().strip_prefix("export type ") else {
                continue;
            };
            let Some((name, tail)) = rest.split_once('=') else {
                continue;
            };
            let tail = tail.trim();
            if !tail.starts_with('{') {
                continue;
            }
            // A one-line record, `{ kind: string }`, closes on its
            // own line and carries no key a reader walks. The gated
            // records are all multi-line, so a closed brace here means
            // there is no body to read.
            if tail.contains('}') {
                continue;
            }
            let mut fields = Vec::new();
            for body in lines.by_ref() {
                let body = body.trim();
                if body == "}" {
                    break;
                }
                let Some((field, kind)) = body.split_once(':') else {
                    continue;
                };
                let field = field.trim();
                // A record a reader walks key by key has plain word
                // keys. An index signature or a method is a different
                // shape, and its record is skipped whole below.
                if !field.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                    continue;
                }
                let optional = kind.trim().trim_end_matches(',').ends_with('?');
                fields.push((
                    field.to_string(),
                    if optional {
                        Field::Optional
                    } else {
                        Field::Required
                    },
                ));
            }
            found.insert(name.trim().to_string(), fields);
        }
        found
    }

    fn holds(source: &str, shapes: &[Shape], whose: &str) {
        let declared = records(source);
        for shape in shapes {
            let fields = declared
                .get(shape.declared)
                .unwrap_or_else(|| panic!("{whose} declares no type {}", shape.declared));
            let read: BTreeMap<&str, Field> = shape.fields.iter().map(|(n, f)| (*n, *f)).collect();
            let written: BTreeMap<&str, Field> =
                fields.iter().map(|(n, f)| (n.as_str(), *f)).collect();
            assert_eq!(
                read.keys().collect::<BTreeSet<_>>(),
                written.keys().collect::<BTreeSet<_>>(),
                "{whose} type {} declares different keys than the reader accepts",
                shape.declared
            );
            for (key, want) in &read {
                assert_eq!(
                    written.get(key),
                    Some(want),
                    "{whose} type {} declares {key} with the wrong optionality",
                    shape.declared
                );
            }
        }
    }

    /// Gate two, the contract half. Every record `contract.d.luau`
    /// declares carries exactly the keys `contract.rs` reads, each with
    /// the same optionality. This is the check that catches a `Knob`
    /// with a required `value` the reader takes as optional, or a
    /// refusal declared to lay an effect the reader forbids.
    #[test]
    fn the_contract_definitions_match_the_reader() {
        holds(
            &definitions("contract.d.luau"),
            CONTRACT_SHAPES,
            "contract.d.luau",
        );
    }

    /// Gate two, the scenario half. Every record `scenario.d.luau`
    /// declares carries exactly the keys `scenario.rs` reads. This is
    /// the check that catches an install option the reader dropped, or
    /// a header key one side grew and the other did not.
    #[test]
    fn the_scenario_definitions_match_the_reader() {
        holds(
            &definitions("scenario.d.luau"),
            SCENARIO_SHAPES,
            "scenario.d.luau",
        );
        // RunOptions is the union of two reader shapes, so it is held
        // against both here rather than through one `names` list.
        let declared = records(&definitions("scenario.d.luau"));
        let run: BTreeSet<&str> = RUN.iter().chain(RUN_KILL).copied().collect();
        let written: BTreeSet<&str> = declared["RunOptions"]
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(
            run, written,
            "RunOptions declares different keys than the two run readers accept"
        );
    }

    /// The words a definitions file declares at the top level, as
    /// `declare function name` and `declare name:`. The `on_<verb>`
    /// words a scenario coins are declared by example, not installed
    /// under those names, so they are not counted against the reader.
    fn declared_words(source: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        for line in source.lines() {
            let word = line
                .strip_prefix("declare function ")
                .and_then(|rest| rest.split('(').next())
                .or_else(|| {
                    line.strip_prefix("declare ")
                        .and_then(|rest| rest.split(':').next())
                });
            if let Some(word) = word {
                let word = word.trim();
                if !word.starts_with("on_") {
                    found.insert(word.to_string());
                }
            }
        }
        found
    }

    fn installed(words: &Table) -> BTreeSet<String> {
        words
            .pairs::<String, Value>()
            .map(|pair| pair.unwrap().0)
            .collect()
    }

    /// Gate two, the vocabulary. Every word a reader installs at the top
    /// level is declared in its definitions file, and every word the
    /// file declares the reader installs. The `on_<verb>` family is
    /// coined by a metatable, so the file declares two of them by
    /// example and the reader installs none by name; both sides drop
    /// them and the rest must match exactly.
    #[test]
    fn every_installed_word_is_declared() {
        let lua = crate::luau::interpreter("scenario").unwrap();
        let scenario = installed(&crate::scenario::vocabulary(&lua).unwrap());
        assert_eq!(
            scenario,
            declared_words(&definitions("scenario.d.luau")),
            "scenario.d.luau declares different words than the reader installs"
        );
        let lua = crate::luau::interpreter("contract").unwrap();
        let contract = installed(&crate::contract::vocabulary(&lua).unwrap());
        assert_eq!(
            contract,
            declared_words(&definitions("contract.d.luau")),
            "contract.d.luau declares different words than the reader installs"
        );
    }
}
