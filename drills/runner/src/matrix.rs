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
    /// More than one machine at once. Nothing hosted offers that.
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
/// Five jobs at once is what a free account is allowed to run on macOS,
/// and the intel smoke is one of them. So two labels of two slots each
/// is the whole of the budget, and a third label would push a job into
/// a queue behind the nightly's own.
const RUNNERS: [(&str, usize); 3] = [("macos-26", 2), ("macos-15", 2), (INTEL, 1)];

/// The Intel runner. It is one label and one slot: what runs there is
/// the smoke, and nothing else can be proved on a machine of that
/// architecture.
pub const INTEL: &str = "macos-15-intel";

/// One job: a runner, which of that runner's slots it is, and the
/// cases it runs in the order it runs them.
#[derive(Serialize, PartialEq, Eq, Debug)]
pub struct Job {
    pub label: String,
    pub slot: usize,
    pub slots: usize,
    pub cases: Vec<String>,
}

/// Which runner labels a scenario with these needs belongs on.
///
/// Everything that is not for a hosted runner comes back empty and
/// stays on the machine under the desk: a scenario that says nothing,
/// one that wants a pristine machine, and one that wants two machines
/// at once. A label on its own does not put a scenario on a runner
/// either — being able to run on a lived-in machine is what does, and
/// the label only narrows which lived-in machine.
pub fn labels(needs: &[Need]) -> Vec<&'static str> {
    if needs.contains(&Need::Intel) {
        return vec![INTEL];
    }
    if !needs.contains(&Need::DirtyOk)
        || needs.contains(&Need::MultiMachine)
        || needs.contains(&Need::Pristine)
    {
        return Vec::new();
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
        return RUNNERS
            .iter()
            .filter(|(label, _)| *label != INTEL)
            .map(|(label, _)| *label)
            .collect();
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
pub fn jobs(scenarios: &[(String, Vec<Need>)]) -> Vec<Job> {
    let mut jobs = Vec::new();
    for (label, slots) in RUNNERS {
        let mut held: Vec<Vec<String>> = vec![Vec::new(); slots];
        for (index, (id, _)) in scenarios
            .iter()
            .filter(|(_, needs)| labels(needs).contains(&label))
            .enumerate()
        {
            held[index % slots].push(id.clone());
        }
        for (slot, cases) in held.into_iter().enumerate() {
            if cases.is_empty() {
                continue;
            }
            jobs.push(Job {
                label: label.to_string(),
                slot,
                slots,
                cases,
            });
        }
    }
    jobs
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

    /// Intel is one machine and one label, whatever else is named:
    /// nothing else can prove what a universal binary does there.
    #[test]
    fn intel_goes_to_the_intel_runner_alone() {
        assert_eq!(labels(&needs(&["intel"])), [INTEL]);
        assert_eq!(labels(&needs(&["intel", "dirty-ok"])), [INTEL]);
    }

    /// The cases go round the slots, and the run reading one job's own
    /// cases reads exactly what the matrix put there.
    #[test]
    fn the_cases_go_round_the_slots_and_the_run_reads_the_same_ones() {
        let held: Vec<(String, Vec<Need>)> = ["a", "b", "c"]
            .iter()
            .map(|id| ((*id).to_string(), needs(&["dirty-ok", "macos-15"])))
            .collect();
        let jobs = jobs(&held);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].cases, ["a", "c"]);
        assert_eq!(jobs[1].cases, ["b"]);
        for job in &jobs {
            assert_eq!(slotted(&held, &job.label, job.slot, job.slots), job.cases);
        }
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
                serde_json::to_string_pretty(&jobs(&held)).unwrap()
            );
        });
    }

    /// A runner with no case for it is no job at all: a job that ran
    /// nothing would still queue a machine and report a green.
    #[test]
    fn a_runner_with_nothing_for_it_is_no_job() {
        assert!(jobs(&[]).is_empty());
        let held = vec![("a".to_string(), needs(&["dirty-ok", "macos-15"]))];
        let jobs = jobs(&held);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].label, "macos-15");
        assert_eq!(jobs[0].slot, 0);
    }
}
