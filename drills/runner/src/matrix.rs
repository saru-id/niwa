//! What a scenario needs of the machine it runs on, and which jobs a
//! batch of scenarios becomes.
//!
//! The function here is pure: a list of scenarios and what each one
//! needs go in, and the jobs come out. That is what makes the whole
//! arrangement testable on this computer, where none of these runners
//! exist. The workflow reads the answer and expands it, and nothing
//! about which case goes where is decided in YAML.

use serde::Serialize;

/// One thing a scenario needs of its machine.
///
/// The words are closed. A scenario that names one nothing here knows
/// is refused when it is read, because a word that quietly meant
/// nothing would send the scenario somewhere nobody chose.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// The machine may already be lived in. A hosted runner ships with
    /// Homebrew, Xcode and a hundred other things, and a scenario that
    /// says this is written to hold anyway.
    DirtyOk,
    /// The machine is a clone of a pinned image and nothing else has
    /// ever touched it. It is what a scenario that says nothing gets.
    Pristine,
    /// The runner label this scenario is for, when it is for one.
    Macos26,
    Macos15,
    /// An Intel machine. Nothing else can prove what a universal
    /// binary does on one.
    Intel,
    /// More than one real machine at once. Nothing hosted offers
    /// that. Stub machines are a different thing: a scenario stands
    /// those with `machines`, in the stub world only.
    MultiMachine,
}

impl Need {
    /// The word a scenario file spells, or nothing.
    pub fn read(word: &str) -> Option<Self> {
        Some(match word {
            "dirty-ok" => Self::DirtyOk,
            "pristine" => Self::Pristine,
            "macos-26" => Self::Macos26,
            "macos-15" => Self::Macos15,
            "intel" => Self::Intel,
            "multi-machine" => Self::MultiMachine,
            _ => return None,
        })
    }

    /// Every word a scenario may spell, in the order a refusal lists
    /// them.
    pub const WORDS: [&'static str; 6] = [
        "dirty-ok",
        "pristine",
        "macos-26",
        "macos-15",
        "intel",
        "multi-machine",
    ];
}

/// The runners a batch may go to, and how many slots each one takes.
///
/// Five macOS jobs at once is the whole of this account's allowance,
/// and the Intel smoke is always one of them. Two labels of two slots
/// each is the other four. Only one batch tier is ever in flight: the
/// generated tier waits on the written one. So whichever tier is
/// going, four slots and the smoke is the most that can be running.
const RUNNERS: [(&str, usize); 2] = [("macos-26", 2), ("macos-15", 2)];

/// The Intel runner. Nothing in a batch goes there: what runs on that
/// machine is the smoke, which is a script of its own, and a scenario
/// that asked for the label is refused rather than slotted onto it.
pub const INTEL: &str = "macos-15-intel";

/// One job: a runner, and which of that runner's slots it is.
///
/// The cases are not in here. The job asks `slotted` for its own, so
/// the run and the matrix read one function rather than passing a
/// list of names through a workflow.
#[derive(Serialize, PartialEq, Eq, Debug)]
pub struct Job {
    pub label: String,
    pub slot: usize,
    pub slots: usize,
}

/// Which runner labels a scenario with these needs belongs on.
///
/// Everything that is not for a hosted runner comes back empty and
/// stays on the machine under the desk: a scenario that says nothing,
/// one that wants a pristine machine, and one that wants two machines
/// at once. A label on its own does not put a scenario on a runner
/// either — being able to run on a lived-in machine is what does, and
/// the label only narrows which lived-in machine.
///
/// The exclusions are read before Intel is. A scenario that asks for
/// an Intel machine and also for a pristine one or for two machines is
/// asking for something no hosted runner offers, and reading Intel
/// first would have sent it to one anyway.
pub fn labels(needs: &[Need]) -> Vec<&'static str> {
    if !needs.contains(&Need::DirtyOk)
        || needs.contains(&Need::MultiMachine)
        || needs.contains(&Need::Pristine)
    {
        return Vec::new();
    }
    if needs.contains(&Need::Intel) {
        return vec![INTEL];
    }
    let named: Vec<&'static str> = RUNNERS
        .iter()
        .filter(|(label, _)| match *label {
            "macos-26" => needs.contains(&Need::Macos26),
            "macos-15" => needs.contains(&Need::Macos15),
            _ => false,
        })
        .map(|(label, _)| *label)
        .collect();
    if named.is_empty() {
        // A scenario that named no label is asking to be proved on
        // every runner the matrix has, which is what a claim about
        // macOS rather than about one release of it needs.
        return RUNNERS.iter().map(|(label, _)| *label).collect();
    }
    named
}

/// The jobs this set of scenarios becomes, in label order and then in
/// slot order.
///
/// The cases go round the slots rather than into blocks: a slot is a
/// sequence run one after another, and a block would put every slow
/// case in one job. A job with no case in it is left out, because a
/// job that runs nothing still queues a machine.
///
/// A scenario bound for the Intel runner is refused here. That machine
/// runs the smoke and nothing else, so a batch job on it would be a
/// job the nightly has no place for.
pub fn jobs(scenarios: &[(String, Vec<Need>)]) -> Result<Vec<Job>, String> {
    if let Some((id, _)) = scenarios
        .iter()
        .find(|(_, needs)| labels(needs).contains(&INTEL))
    {
        return Err(crate::report::refusal(
            "reading the jobs this batch becomes",
            &format!(
                "\"{id}\" needs an Intel machine, and the only thing that runs on one is the smoke"
            ),
            "take \"intel\" out of what that scenario needs, then ask for the jobs again",
        ));
    }
    Ok(RUNNERS
        .into_iter()
        .flat_map(|(label, slots)| {
            (0..slots).map(move |slot| Job {
                label: label.to_string(),
                slot,
                slots,
            })
        })
        .filter(|job| !slotted(scenarios, &job.label, job.slot, job.slots).is_empty())
        .collect())
}

/// The cases one job runs, out of the whole set.
///
/// It is the same reading `jobs` does, asked one job at a time. The
/// run and the matrix must agree on which case is whose, and they
/// agree by asking one function rather than by passing a list of
/// names through a workflow.
pub fn slotted(
    scenarios: &[(String, Vec<Need>)],
    label: &str,
    slot: usize,
    slots: usize,
) -> Vec<String> {
    scenarios
        .iter()
        .filter(|(_, needs)| labels(needs).contains(&label))
        .map(|(id, _)| id.clone())
        .enumerate()
        .filter(|(index, _)| slots > 0 && index % slots == slot)
        .map(|(_, id)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn needs(words: &[&str]) -> Vec<Need> {
        words.iter().filter_map(|word| Need::read(word)).collect()
    }

    /// A word the vocabulary does not hold is nothing, and the reader
    /// is what refuses it.
    #[test]
    fn every_word_reads_and_nothing_else_does() {
        for word in Need::WORDS {
            assert!(Need::read(word).is_some(), "{word}");
        }
        assert!(Need::read("macos-14").is_none());
        assert!(Need::read("dirty_ok").is_none());
    }

    /// Absence is today's behavior: a scenario that needs nothing runs
    /// where it has always run, which is a clone of a pinned image.
    #[test]
    fn a_scenario_that_needs_nothing_goes_to_no_runner() {
        assert!(labels(&[]).is_empty());
        assert!(labels(&needs(&["pristine"])).is_empty());
        assert!(labels(&needs(&["multi-machine"])).is_empty());
        // A label without dirty-ok is a scenario that still wants a
        // machine nothing has touched.
        assert!(labels(&needs(&["macos-15"])).is_empty());
    }

    /// A scenario that holds on a lived-in machine goes to both
    /// runners, or to the ones it named.
    #[test]
    fn a_dirty_ok_scenario_goes_to_the_runners_it_named() {
        assert_eq!(labels(&needs(&["dirty-ok"])), ["macos-26", "macos-15"]);
        assert_eq!(labels(&needs(&["dirty-ok", "macos-15"])), ["macos-15"]);
        assert_eq!(
            labels(&needs(&["dirty-ok", "macos-15", "macos-26"])),
            ["macos-26", "macos-15"]
        );
    }

    /// Intel is one machine and one label, and the exclusions are read
    /// first: a machine nothing has touched is not on offer there
    /// either.
    #[test]
    fn intel_goes_to_the_intel_runner_alone() {
        assert_eq!(labels(&needs(&["intel", "dirty-ok"])), [INTEL]);
        assert!(labels(&needs(&["intel"])).is_empty());
        assert!(labels(&needs(&["intel", "dirty-ok", "pristine"])).is_empty());
        assert!(labels(&needs(&["intel", "dirty-ok", "multi-machine"])).is_empty());
    }

    /// The Intel machine runs the smoke and no batch. A scenario that
    /// asks for one is refused by name rather than slotted onto a job
    /// the nightly has no place for.
    #[test]
    fn a_scenario_bound_for_the_intel_runner_is_refused() {
        let held = vec![("x".to_string(), needs(&["dirty-ok", "intel"]))];
        let refused = jobs(&held).err().unwrap();
        assert!(
            refused.contains("\"x\" needs an Intel machine"),
            "{refused}"
        );
        assert!(refused.contains("nothing was touched"), "{refused}");
    }

    /// The cases go round the slots, and the run reading one job's own
    /// cases reads exactly what the matrix put there.
    #[test]
    fn the_cases_go_round_the_slots_and_the_run_reads_the_same_ones() {
        let held: Vec<(String, Vec<Need>)> = ["a", "b", "c"]
            .iter()
            .map(|id| ((*id).to_string(), needs(&["dirty-ok", "macos-15"])))
            .collect();
        let jobs = jobs(&held).unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(
            slotted(&held, &jobs[0].label, jobs[0].slot, jobs[0].slots),
            ["a", "c"]
        );
        assert_eq!(
            slotted(&held, &jobs[1].label, jobs[1].slot, jobs[1].slots),
            ["b"]
        );
    }

    /// The jobs the written scenarios become today, frozen.
    ///
    /// Absence means today's behavior, so this is empty: not one of
    /// the scenarios in the tree declares what it needs, and every one
    /// of them runs where it has always run. A scenario that starts
    /// declaring `dirty-ok` moves a job into this file, which is a
    /// change somebody reads rather than one that lands quietly.
    #[test]
    fn the_jobs_the_written_scenarios_become_are_frozen() {
        let scenarios = crate::discover(
            &std::path::Path::new(crate::REPO).join("drills/scenarios"),
            None,
        )
        .unwrap();
        let held = crate::needing(&scenarios).unwrap();
        let mut settings = insta::Settings::clone_current();
        settings.set_snapshot_path("../../snapshots");
        settings.set_prepend_module_to_snapshot(false);
        settings.bind(|| {
            insta::assert_snapshot!(
                "matrix__the-runner-jobs",
                serde_json::to_string_pretty(&jobs(&held).unwrap()).unwrap()
            );
        });
    }

    /// A runner with no case for it is no job at all: a job that ran
    /// nothing would still queue a machine and report a green.
    #[test]
    fn a_runner_with_nothing_for_it_is_no_job() {
        assert!(jobs(&[]).unwrap().is_empty());
        let held = vec![("a".to_string(), needs(&["dirty-ok", "macos-15"]))];
        let jobs = jobs(&held).unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].label, "macos-15");
        assert_eq!(jobs[0].slot, 0);
    }
}
