//! Folding and the conflict lint.
//!
//! Two declarations with the same identity and the same spec fold into
//! one, harmlessly. Same identity with a different spec is a conflict
//! — unless one side is a host file, which is the override mechanism
//! working as intended: later declaration wins, merged per key.

use std::collections::{HashMap, HashSet};

use super::action::Resolution;
use super::{Declaration, Identity, Provenance};

#[derive(Debug)]
pub struct Analysis {
    /// One effective declaration per identity, in first-declared
    /// order. A host declaration wins over a module's; the last host
    /// declaration wins among hosts.
    pub effective: Vec<Declaration>,
    /// Every declaration as made, overridden ones included, for
    /// `explain`'s layer-by-layer story.
    pub all: Vec<Declaration>,
    pub conflicts: Vec<Conflict>,
    /// Whether the config read any result field: past the first
    /// change, such reads are predictions until apply.
    pub results_read: bool,
    /// Config-relative names of the chunks that loaded, for the
    /// unrequired-module lint.
    pub loaded: Vec<String>,
}

impl Analysis {
    /// Every declaration a host file overrides, by identity and place.
    pub fn overridden(&self) -> HashSet<(String, String)> {
        self.losers()
            .map(|declaration| {
                (
                    declaration.identity.to_string(),
                    declaration.provenance.to_string(),
                )
            })
            .collect()
    }

    /// What this run knows of the override, for the pass after it:
    /// each identity's winner, and the identities a host file
    /// overrides.
    pub fn resolution(&self) -> Resolution {
        Resolution {
            winners: self
                .effective
                .iter()
                .map(|declaration| (declaration.identity.clone(), declaration.clone()))
                .collect(),
            overridden: self
                .losers()
                .map(|declaration| declaration.identity.clone())
                .collect(),
            kept: Vec::new(),
        }
    }

    /// The declarations whose spec is not the spec their identity
    /// resolved to. A declaration that only repeats the winner folds,
    /// and is not here.
    fn losers(&self) -> impl Iterator<Item = &Declaration> {
        let resolved: HashMap<&Identity, &super::Value> = self
            .effective
            .iter()
            .map(|declaration| (&declaration.identity, &declaration.spec))
            .collect();
        self.all.iter().filter(move |declaration| {
            resolved
                .get(&declaration.identity)
                .is_some_and(|spec| **spec != declaration.spec)
        })
    }
}

#[derive(Debug)]
pub struct Conflict {
    pub identity: Identity,
    /// One location per distinct spec, in declaration order.
    pub locations: Vec<Provenance>,
}

/// The one precedence rule for a shared identity, stated once: the
/// last host declaration wins; without one, the first appearance
/// stands. Returns the winning position in declaration order.
pub fn wins<'a, I: IntoIterator<Item = &'a super::Unit>>(units: I) -> Option<usize> {
    let mut winner = None;
    for (index, unit) in units.into_iter().enumerate() {
        if winner.is_none() || unit.is_host() {
            winner = Some(index);
        }
    }
    winner
}

pub fn analyze(declarations: &[Declaration]) -> Analysis {
    let mut order: Vec<&Identity> = Vec::new();
    let mut groups: HashMap<&Identity, Vec<&Declaration>> = HashMap::new();
    for declaration in declarations {
        groups
            .entry(&declaration.identity)
            .or_insert_with(|| {
                order.push(&declaration.identity);
                Vec::new()
            })
            .push(declaration);
    }

    let mut conflicts = Vec::new();
    for identity in &order {
        let group = &groups[*identity];
        // Hosts may disagree with modules; that is the override. Two
        // non-host declarations disagreeing, or two host declarations
        // disagreeing, is a conflict.
        for layer in [false, true] {
            let layer_declarations: Vec<&&Declaration> =
                group.iter().filter(|d| d.unit.is_host() == layer).collect();
            let Some(first) = layer_declarations.first() else {
                continue;
            };
            if layer_declarations.iter().all(|d| d.spec == first.spec) {
                continue;
            }
            let mut locations = Vec::new();
            let mut seen_specs: Vec<&super::Value> = Vec::new();
            for declaration in &layer_declarations {
                if !seen_specs.contains(&&declaration.spec) {
                    seen_specs.push(&declaration.spec);
                    locations.push(declaration.provenance.clone());
                }
            }
            conflicts.push(Conflict {
                identity: (*identity).clone(),
                locations,
            });
        }
    }

    let effective = order
        .iter()
        .map(|identity| {
            let group = &groups[*identity];
            wins(group.iter().map(|d| &d.unit)).map(|index| group[index].clone())
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();

    Analysis {
        effective,
        all: declarations.to_vec(),
        conflicts,
        results_read: false,
        loaded: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::{Kind, Unit, Value};
    use super::*;

    fn declaration(key: &str, value: i64, unit: Unit, line: u32) -> Declaration {
        let mut fields = BTreeMap::new();
        fields.insert("value".to_string(), Value::Int(value));
        Declaration {
            identity: Identity::new(Kind::Defaults, key),
            spec: Value::Map(fields),
            provenance: Provenance {
                file: "test.luau".to_string(),
                line,
            },
            unit,
            privileged: false,
        }
    }

    #[test]
    fn identical_declarations_fold_into_one_resource() {
        let declarations = vec![
            declaration("d:k", 1, Unit::Module("a".to_string()), 1),
            declaration("d:k", 1, Unit::Module("b".to_string()), 2),
        ];
        let analysis = analyze(&declarations);
        assert_eq!(analysis.effective.len(), 1);
        assert!(analysis.conflicts.is_empty());
        assert!(analysis.overridden().is_empty());
    }

    #[test]
    fn two_modules_disagreeing_is_a_conflict_with_both_locations() {
        let declarations = vec![
            declaration("d:k", 1, Unit::Module("a".to_string()), 5),
            declaration("d:k", 2, Unit::Module("b".to_string()), 9),
        ];
        let analysis = analyze(&declarations);
        assert_eq!(analysis.conflicts.len(), 1);
        let conflict = &analysis.conflicts[0];
        assert_eq!(conflict.locations.len(), 2);
        assert_eq!(conflict.locations[0].line, 5);
        assert_eq!(conflict.locations[1].line, 9);
    }

    #[test]
    fn a_host_overriding_a_module_is_not_a_conflict() {
        let declarations = vec![
            declaration("d:k", 1, Unit::Module("a".to_string()), 5),
            declaration("d:k", 2, Unit::Host("laptop".to_string()), 3),
        ];
        let analysis = analyze(&declarations);
        assert_eq!(analysis.effective.len(), 1);
        assert!(analysis.conflicts.is_empty());
        assert_eq!(
            analysis.overridden(),
            HashSet::from([("defaults:d:k".to_string(), "test.luau:5".to_string())])
        );
    }

    #[test]
    fn the_resolution_names_each_winner_and_only_the_overridden_keys() {
        let declarations = vec![
            declaration("d:k", 1, Unit::Module("a".to_string()), 5),
            declaration("d:same", 1, Unit::Module("a".to_string()), 6),
            declaration("d:k", 2, Unit::Host("laptop".to_string()), 3),
            declaration("d:same", 1, Unit::Host("laptop".to_string()), 4),
        ];
        let resolution = analyze(&declarations).resolution();
        let overridden = Identity::new(Kind::Defaults, "d:k");
        assert_eq!(resolution.overridden, HashSet::from([overridden.clone()]));
        assert_eq!(resolution.winners.len(), 2);
        assert_eq!(
            resolution
                .winners
                .get(&overridden)
                .map(|winner| &winner.unit),
            Some(&Unit::Host("laptop".to_string()))
        );
        assert!(resolution.kept.is_empty());
    }

    #[test]
    fn init_disagreeing_with_a_module_is_a_conflict() {
        let declarations = vec![
            declaration("d:k", 1, Unit::Init, 2),
            declaration("d:k", 2, Unit::Module("a".to_string()), 7),
        ];
        let analysis = analyze(&declarations);
        assert_eq!(analysis.conflicts.len(), 1);
    }
}
