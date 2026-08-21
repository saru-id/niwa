//! One case, drawn from the pool by one seed.

use std::collections::BTreeSet;

use super::pool::{Declaration, POOL};
use super::rng::Rng;

/// One verb a case runs, in the order it runs them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// What a toolchain spec resolves to today is the lockfile's, and
    /// a declaration with no pin is a doctor failure. A case that
    /// draws one pins it before it applies anything.
    Update,
    Apply,
    Undo,
}

impl Verb {
    /// The word the file name and the shape line use.
    pub const fn shape(self) -> &'static str {
        match self {
            Self::Update => "update",
            Self::Apply => "apply",
            Self::Undo => "undo",
        }
    }

    /// The command the scenario runs.
    pub const fn command(self) -> &'static str {
        match self {
            Self::Update => "niwa update",
            Self::Apply => "niwa apply --yes",
            Self::Undo => "niwa undo --yes",
        }
    }
}

/// The verb sequences a case may run.
///
/// Every one of them ends on a machine the laws can read, and every
/// one is a shape a person runs: converge, converge again, take it
/// back, put it back.
const SEQUENCES: [&[Verb]; 4] = [
    &[Verb::Apply],
    &[Verb::Apply, Verb::Apply],
    &[Verb::Apply, Verb::Undo],
    &[Verb::Apply, Verb::Undo, Verb::Apply],
];

/// How many declarations a case draws. Fewer than two is a config
/// with nothing to order; more than six is a case whose failure takes
/// longer to read than to reproduce.
const LEAST: usize = 2;
const MOST: usize = 6;

/// One case: what it declares, in what order, and what it then runs.
pub struct Case {
    pub index: usize,
    pub declarations: Vec<&'static Declaration>,
    pub verbs: Vec<Verb>,
}

impl Case {
    /// The case's id, which is its file's stem and the name in its
    /// own header.
    pub fn name(&self) -> String {
        let verbs: Vec<&str> = self.verbs.iter().map(|verb| verb.shape()).collect();
        format!("{:03}-{}", self.index, verbs.join("-"))
    }

    /// The directories a machine already living with these
    /// declarations has, each named once and in one order.
    pub fn rooms(&self) -> BTreeSet<&'static str> {
        self.declarations
            .iter()
            .flat_map(|held| held.rooms.iter().copied())
            .collect()
    }
}

/// Draw one case. The seed and the case's own number are the whole
/// input, so the same two give the same case on any machine.
pub fn draw(seed: &str, version: u32, index: usize) -> Case {
    let mut rng = Rng::of(seed, version, index);
    let drawn = rng.between(LEAST, MOST);
    // One shuffle does both halves of the draw: the first few of a
    // shuffled pool are a draw without replacement, and the order
    // they came out in is the order the config declares them.
    let mut order: Vec<usize> = (0..POOL.len()).collect();
    rng.shuffle(&mut order);
    let declarations: Vec<&'static Declaration> =
        order.iter().take(drawn).map(|at| &POOL[*at]).collect();
    let mut verbs = SEQUENCES[rng.below(SEQUENCES.len())].to_vec();
    if declarations.iter().any(|held| held.pins) {
        verbs.insert(0, Verb::Update);
    }
    Case {
        index,
        declarations,
        verbs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One seed and one number are the whole input.
    #[test]
    fn the_same_seed_draws_the_same_case() {
        for index in 0..32 {
            let first = draw("niwa", 1, index);
            let again = draw("niwa", 1, index);
            assert_eq!(first.name(), again.name());
            assert_eq!(
                first
                    .declarations
                    .iter()
                    .map(|held| held.shape)
                    .collect::<Vec<&str>>(),
                again
                    .declarations
                    .iter()
                    .map(|held| held.shape)
                    .collect::<Vec<&str>>()
            );
        }
    }

    /// A case declares between two and six things, and never one
    /// thing twice.
    #[test]
    fn a_case_draws_without_replacement() {
        for index in 0..256 {
            let case = draw("niwa", 1, index);
            assert!((LEAST..=MOST).contains(&case.declarations.len()));
            let mut shapes: Vec<&str> = case.declarations.iter().map(|held| held.shape).collect();
            let drawn = shapes.len();
            shapes.sort_unstable();
            shapes.dedup();
            assert_eq!(shapes.len(), drawn);
        }
    }

    /// A declaration that pins is a doctor failure until an update
    /// has resolved it, so the case that draws one updates first and
    /// nothing else does.
    #[test]
    fn a_case_that_pins_updates_before_it_applies() {
        let mut pinned = 0;
        for index in 0..256 {
            let case = draw("niwa", 1, index);
            let pins = case.declarations.iter().any(|held| held.pins);
            assert_eq!(case.verbs.first() == Some(&Verb::Update), pins);
            pinned += usize::from(pins);
        }
        assert!(pinned > 0, "no case in 256 drew a declaration that pins");
    }

    /// Every case applies. A case that never did would leave a
    /// machine no law has anything to say about.
    #[test]
    fn every_case_applies() {
        for index in 0..256 {
            assert!(draw("niwa", 1, index).verbs.contains(&Verb::Apply));
        }
    }
}
