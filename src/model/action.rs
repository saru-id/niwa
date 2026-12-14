//! The verdict vocabulary: what a comparison concluded, and the plan
//! screen built from it. These are model shapes, below every
//! provider, so providers and orchestrators can both name a verdict
//! without depending on one another.

use std::collections::{HashMap, HashSet};

use super::{Declaration, Identity};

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

pub struct Item {
    pub declaration: Declaration,
    pub action: Action,
}

pub struct Plan {
    pub items: Vec<Item>,
    /// How the execute pass settles the identities a host file
    /// overrides, so it answers the config as the plan pass did.
    pub resolution: Resolution,
}

/// How a pass settles the declarations of an identity a host file
/// overrides. A quiet run of the config before the plan pass gives the
/// plan pass its resolution, and the plan gives the execute pass one.
#[derive(Default)]
pub struct Resolution {
    /// The declaration each identity resolves to.
    pub winners: HashMap<Identity, Declaration>,
    /// The identities a host file overrides. Each settles once, as its
    /// winner, where a pass first declares it, and every declaration
    /// of it answers the config with that one result.
    pub overridden: HashSet<Identity>,
    /// Declarations the plan pass settled as their own, each with the
    /// verdict it gave. The fold leaves them out of `items`. The
    /// execute pass leaves each as it stands and answers with that
    /// verdict. Only an override no earlier pass saw lands here: the
    /// quiet pass did not make the host's declaration, and the plan
    /// pass reached this one before it.
    pub kept: Vec<Item>,
}

impl Plan {
    pub fn pending(&self) -> usize {
        self.items
            .iter()
            .filter(|item| matches!(item.action, Action::Create | Action::Change { .. }))
            .count()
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
