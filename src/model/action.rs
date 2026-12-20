//! The verdict vocabulary: what a comparison concluded, and the plan
//! screen built from it. These are model shapes, below every
//! provider, so providers and orchestrators can both name a verdict
//! without depending on one another.

use super::Declaration;

#[derive(Clone)]
pub enum Action {
    /// Nothing to do; the machine already agrees.
    InSync,
    /// The resource does not exist yet.
    Create,
    /// The resource exists with another value.
    Change { detail: String },
    /// No provider reads this kind yet.
    Unchecked,
}

#[derive(Clone)]
pub struct Item {
    pub declaration: Declaration,
    pub action: Action,
}

pub struct Plan {
    pub items: Vec<Item>,
    /// The declarations a host file overrides, each with the verdict
    /// the plan pass gave it. The fold leaves them out of `items`.
    pub overridden: Vec<Item>,
    /// The declarations the plan pass answered with the verdict of the
    /// host declaration that wins their identity, each with that
    /// verdict.
    pub answered: Vec<Item>,
}

impl Plan {
    pub fn pending(&self) -> usize {
        self.items
            .iter()
            .filter(|item| matches!(item.action, Action::Create | Action::Change { .. }))
            .count()
    }

    /// The winners of the identities a host declaration wins or two
    /// declarations with different specs share.
    pub fn contested(&self) -> Vec<Item> {
        self.items
            .iter()
            .filter(|item| {
                item.declaration.unit.is_host()
                    || self
                        .overridden
                        .iter()
                        .any(|loser| loser.declaration.identity == item.declaration.identity)
            })
            .cloned()
            .collect()
    }

    pub fn unchecked(&self) -> usize {
        self.items
            .iter()
            .filter(|item| matches!(item.action, Action::Unchecked))
            .count()
    }
}

/// What `--force` covers: nothing, everything, or the named targets
/// alone — the design's per-file overwrite consent.
#[derive(Clone)]
pub enum ForceScope {
    None,
    All,
    Targets(Vec<String>),
}

impl ForceScope {
    pub fn covers(&self, key: &str) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Targets(targets) => targets.iter().any(|target| target == key),
        }
    }
}
