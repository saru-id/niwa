//! One case, drawn from the pool by one seed.

use std::collections::BTreeSet;

use super::pool::{Declaration, POOL};
use super::rng::Rng;

/// One step a case takes, in the order it takes them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// What a toolchain spec resolves to today is the lockfile's, and
    /// a declaration with no pin is a doctor failure. A case that
    /// draws one pins it before it applies anything.
    Update,
    Apply,
    /// An apply killed after this many of its own calls.
    Killed(u32),
    Undo,
    /// A plan, and the exit it is held to: 0 on a machine that
    /// matches the config, 2 where work is pending.
    Plan(i32),
    /// A check. It reads the config rather than the machine, so it
    /// exits 0 whether or not anything has drifted underneath it.
    Check,
    /// The scenario's own hand, breaking one declaration that had
    /// converged.
    Drift(&'static str),
}

/// What an apply asks its machine before it applies anything.
///
/// One read of the terminal's width, then the machine's own facts
/// once per pass: three in the pass that plans and three in the pass
/// that executes. A declaration niwa reads a tool for adds its own
/// question to the planning pass, which is what `reads` counts. The
/// call after all of them is the first one a declaration makes, so a
/// wound placed here freezes the apply inside its work rather than
/// beside it.
///
/// A niwa that asked its machine something else on the way in would
/// move the wound, and a batch is what would say so.
const PREAMBLE: u32 = 7;

impl Verb {
    /// The word the file name and the shape line use.
    pub const fn shape(self) -> &'static str {
        match self {
            Self::Update => "update",
            Self::Apply => "apply",
            Self::Killed(_) => "killed",
            Self::Undo => "undo",
            Self::Plan(_) => "plan",
            Self::Check => "check",
            Self::Drift(_) => "drift",
        }
    }
}

/// The verb sequences this case may run, given what it declares.
///
/// Every one of them ends on a machine the laws can read, and every
/// one is a shape a person runs: converge, converge again, look
/// before converging, break something and converge again, take it
/// back, put it back, be interrupted and carry on.
///
/// A plan or a check stands only where its own exit is known: right
/// after an apply that converged, or right after a hand that drifted
/// the machine. Anywhere else the exit would be a guess, and a
/// generated case has nobody to correct it.
fn sequences(drawn: &[&'static Declaration], drift: Option<&'static str>) -> Vec<Vec<Verb>> {
    let mut held = vec![
        vec![Verb::Apply],
        vec![Verb::Apply, Verb::Apply],
        vec![Verb::Plan(2), Verb::Apply],
        vec![Verb::Apply, Verb::Plan(0), Verb::Apply],
        vec![Verb::Apply, Verb::Check, Verb::Apply],
        vec![Verb::Apply, Verb::Undo],
        vec![Verb::Apply, Verb::Undo, Verb::Apply],
    ];
    if let Some(drift) = drift {
        held.push(vec![
            Verb::Apply,
            Verb::Drift(drift),
            Verb::Plan(2),
            Verb::Apply,
        ]);
        held.push(vec![
            Verb::Apply,
            Verb::Drift(drift),
            Verb::Check,
            Verb::Apply,
        ]);
    }
    // A case killed mid-apply needs work behind the call it is frozen
    // at, and only a declaration that reaches a tool while the
    // resources land puts work there. One whose work also runs off the
    // main thread rules the wound out instead: the numbers its calls
    // take are not the run's to promise.
    if drawn.iter().any(|held| held.tooled) && !drawn.iter().any(|held| held.racy) {
        let reads: u32 = drawn.iter().map(|held| held.reads).sum();
        held.push(vec![Verb::Killed(PREAMBLE + reads), Verb::Apply]);
    }
    held
}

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

    /// Can this case be proved on a machine somebody else has lived
    /// on?
    ///
    /// Only if everything it declares stays inside its own home. The
    /// runner's Homebrew prefix is the job's and comes with formulae
    /// already in it, so a case that declares one would be judged
    /// against work it did not do.
    pub fn home_only(&self) -> bool {
        self.declarations.iter().all(|held| held.home_only)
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
    // Which declaration a drifting case breaks is drawn before the
    // sequence, because it is what says whether a drifting sequence
    // is on offer at all.
    let drifts: Vec<&'static str> = declarations.iter().filter_map(|held| held.drift).collect();
    let drift = if drifts.is_empty() {
        None
    } else {
        Some(drifts[rng.below(drifts.len())])
    };
    let sequences = sequences(&declarations, drift);
    let mut verbs = sequences[rng.below(sequences.len())].clone();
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

    /// A killed apply is frozen at the first call a declaration
    /// makes, so a case that has none would be frozen on the way out
    /// of a run whose work was already done.
    #[test]
    fn a_killed_case_declares_something_that_makes_a_call() {
        let mut killed = 0;
        for index in 0..256 {
            let case = draw("niwa", 1, index);
            if !case
                .verbs
                .iter()
                .any(|verb| matches!(verb, Verb::Killed(_)))
            {
                continue;
            }
            killed += 1;
            assert!(case.declarations.iter().any(|held| held.tooled));
            assert!(!case.declarations.iter().any(|held| held.racy));
        }
        assert!(killed > 0, "no case in 256 was killed");
    }

    /// The hand that drifts a machine breaks one of the things that
    /// case declared. Anything else would leave the case proving that
    /// niwa restored something it never owned.
    #[test]
    fn a_drifting_case_breaks_something_it_declared() {
        let mut drifted = 0;
        for index in 0..256 {
            let case = draw("niwa", 1, index);
            for verb in &case.verbs {
                let Verb::Drift(command) = verb else {
                    continue;
                };
                drifted += 1;
                assert!(
                    case.declarations
                        .iter()
                        .any(|held| held.drift == Some(*command))
                );
            }
        }
        assert!(drifted > 0, "no case in 256 drifted");
    }

    /// A plan or a check stands only where its own exit is known: on
    /// a machine nothing has applied to yet, right after an apply that
    /// converged, or right after the hand that drifted it. Anywhere
    /// else the exit would be a guess, and a generated case has nobody
    /// to correct it.
    #[test]
    fn a_plan_stands_where_its_own_exit_is_known() {
        for index in 0..256 {
            let case = draw("niwa", 1, index);
            for (at, verb) in case.verbs.iter().enumerate() {
                let before = at.checked_sub(1).and_then(|back| case.verbs.get(back));
                match verb {
                    // Nothing has applied yet, so the whole config is
                    // pending.
                    Verb::Plan(2) if matches!(before, None | Some(Verb::Update)) => {}
                    Verb::Plan(2) => assert!(matches!(before, Some(Verb::Drift(_)))),
                    Verb::Plan(0) => assert!(matches!(before, Some(Verb::Apply))),
                    Verb::Check => {
                        assert!(matches!(before, Some(Verb::Apply | Verb::Drift(_))));
                    }
                    _ => {}
                }
            }
        }
    }
}
