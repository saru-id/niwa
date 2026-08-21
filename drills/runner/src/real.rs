//! The real-world tier as a run sees it: which scenarios it is for,
//! the guest each one gets, and what happens to that guest afterwards.
//!
//! Everything a real-world run shares sits here. The two permits, the
//! payload every guest mounts, the keys, and whether a failure has
//! already kept its machine. A stub run holds one of these too and
//! asks it nothing: the stub world builds a directory and throws it
//! away.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::contract::Contracts;
use crate::execute::Verdict;
use crate::images::Images;
use crate::machine::{Guest, World};
use crate::scenario::Scenario;
use crate::vm::drive::{Permits, Pin, Running, keeps, named, teardown};

/// What the person asked for on the command line.
pub struct Tier {
    pub world: World,
    /// How many guests may run at once. Two is what macOS allows.
    pub vms: usize,
    /// Keep every failed machine, not only the first.
    pub keep: bool,
}

/// Everything a real-world run shares.
pub struct Run {
    world: World,
    keep: bool,
    permits: Permits,
    /// Whether a failure has already kept its guest. Only the first
    /// one does, because that is the one a person goes and reads.
    kept: Mutex<bool>,
    /// The base states a scenario may name. It is read once: a run
    /// that read it per scenario could clone two different images
    /// under one pin.
    images: Option<Images>,
    /// The directory every guest mounts read-only. It holds the
    /// binary under test, the shim and nothing else.
    payload: PathBuf,
    /// Where a guest's key pair stands. It outlives the run, because
    /// a kept machine is reached with it.
    keys: PathBuf,
    /// The release this run serves out of the binary under test, for
    /// the scenarios that install niwa the way a person does.
    release: Option<crate::release::Serving>,
    /// No two clones of one run share a number, and a scenario judged
    /// on a second machine has two clones alive at once.
    nonce: AtomicU64,
}

/// Where the tier keeps what it makes, from the repository root.
pub const UNDER: &str = "target/drills/real";

impl Run {
    /// Read what a real-world run needs before any scenario starts.
    ///
    /// A stub run reads none of it. The refusals here are about this
    /// computer rather than about a scenario, so they come before the
    /// first machine is built.
    pub fn open(tier: &Tier, niwa: &Path) -> Result<Self, String> {
        let under = Path::new(crate::REPO).join(UNDER);
        let mut held = Self {
            world: tier.world,
            keep: tier.keep,
            permits: Permits::new(tier.vms),
            kept: Mutex::new(false),
            images: None,
            payload: under.join("payload"),
            keys: under.join("keys"),
            release: None,
            nonce: AtomicU64::new(0),
        };
        if tier.world == World::Stub {
            return Ok(held);
        }
        held.images = Some(Images::load(Path::new(crate::REPO))?);
        held.release = Some(crate::release::Serving::open(&under, niwa)?);
        // The payload is laid once and mounted read-only by every
        // guest, so two scenarios cannot be running different builds.
        std::fs::create_dir_all(&held.payload).map_err(|error| {
            unlaid(&format!("{} was not made: {error}", held.payload.display()))
        })?;
        let shim = niwa.with_file_name(SHIM);
        for (from, name) in [(niwa, "niwa"), (shim.as_path(), SHIM)] {
            std::fs::copy(from, held.payload.join(name)).map_err(|error| {
                unlaid(&format!(
                    "{} was not put in the payload: {error}",
                    from.display()
                ))
            })?;
        }
        Ok(held)
    }

    /// The directory every guest mounts read-only.
    pub fn payload(&self) -> &Path {
        &self.payload
    }

    /// Where a guest's key pair stands.
    pub fn keys(&self) -> &Path {
        &self.keys
    }

    /// Why this scenario is not this run's, if it is not.
    ///
    /// A scenario names one world. A run that quietly judged a
    /// scenario in the other one would print a green line for a claim
    /// nothing tried.
    pub fn elsewhere(&self, scenario: &Scenario) -> Option<String> {
        if scenario.only == self.world {
            return None;
        }
        Some(match self.world {
            World::Stub => {
                "the scenario is the real world's, and this run is the stub world".to_string()
            }
            World::Real => {
                "the scenario is the stub world's, and this run is the real world".to_string()
            }
        })
    }

    /// One scenario, judged, and whether a second machine is what
    /// judged it.
    ///
    /// A law never retries: what it read is a judgment about niwa, and
    /// reading it twice would turn a real failure into a coin toss.
    /// Everything before the laws is the machine and the connection to
    /// it, and either of those may simply have been unlucky, so a case
    /// is judged again once, on a machine that has never been touched.
    pub fn judge(
        &self,
        scenario: &Scenario,
        source: &Path,
        niwa: &Path,
        contracts: &Contracts,
    ) -> (Verdict, bool) {
        if self.world == World::Stub {
            return (
                crate::execute::scenario(scenario, source, niwa, contracts, self.world, None),
                false,
            );
        }
        // The first machine of a scenario that may be judged again
        // keeps nothing: the report a person reads after a retry is
        // the second machine's, so the second machine is the one that
        // has to be standing when they go to read it.
        let first = self.once(scenario, source, niwa, contracts, true);
        let Verdict::Red(red) = &first else {
            return (first, false);
        };
        if !red.retryable {
            return (first, false);
        }
        let again = self.once(scenario, source, niwa, contracts, false);
        match again {
            Verdict::Green(judged) => (Verdict::Green(judged), true),
            // The second machine's report is the one a person reads:
            // it is the machine that is still standing.
            otherwise @ Verdict::Red(_) => (otherwise, false),
        }
    }

    /// One scenario on one guest, from the clone to the teardown.
    fn once(
        &self,
        scenario: &Scenario,
        source: &Path,
        niwa: &Path,
        contracts: &Contracts,
        retrying: bool,
    ) -> Verdict {
        let unbooted = |happened: String| Verdict::unbooted(&scenario.id, source, &happened);
        let Some(images) = &self.images else {
            return unbooted("the run read no images at all".to_string());
        };
        let Some(image) = images.state(&scenario.base) else {
            return unbooted(format!(
                "no base state called \"{}\" is pinned",
                scenario.base
            ));
        };
        let churn = match crate::churn::load(Path::new(crate::REPO), &image.churn) {
            Ok(churn) => churn,
            Err(refusal) => return unbooted(refusal),
        };
        // The place is taken before the clone and given back after
        // the teardown, so the count is of guests and never of
        // threads waiting to make one.
        let _permit = self.permits.take();
        let name = named(&scenario.id, self.nonce.fetch_add(1, Ordering::Relaxed));
        let pin = Pin {
            image: &image.name(),
            user: &image.user,
            password: &image.password,
        };
        let mut running = match Running::boot(&pin, &name, &self.payload, &self.keys) {
            Ok(running) => running,
            Err(happened) => return unbooted(happened),
        };
        let home = PathBuf::from("/Users").join(&image.user);
        let host = running.host(&image.user);
        // The address a guest reaches this computer at is the gateway
        // of the network tart put the guest on, and the guest is what
        // knows it. A run that guessed would be guessing at the one
        // thing the fetch depends on.
        let release = match self.release.as_ref().map(|serving| {
            crate::vm::drive::asked(&host, &running.key, GATEWAY)
                .map(|answered| serving.reached(answered.trim()))
        }) {
            None => None,
            Some(Ok(release)) => Some(release),
            Some(Err(happened)) => {
                running.take_away(&teardown(false, false));
                return unbooted(format!(
                    "the guest named no gateway to reach this computer at, so the release it would install could not be addressed: {happened}"
                ));
            }
        };
        let guest = Guest {
            vm: running.name.clone(),
            host: host.clone(),
            key: running.key.clone(),
            payload: PathBuf::from(SHARE),
            home: home.clone(),
            churn,
            release,
        };
        let key = guest.key.clone();
        let verdict =
            crate::execute::scenario(scenario, source, niwa, contracts, self.world, Some(guest));
        let green = matches!(verdict, Verdict::Green(_));
        let kept = self.keeps(
            green,
            retrying && matches!(&verdict, Verdict::Red(red) if red.retryable),
        );
        if !green {
            let into = Path::new(crate::REPO).join(UNDER).join(&scenario.id);
            let places = artifacts(&home, &name);
            if let Err(happened) = crate::vm::drive::pull(&host, &key, &places, &into) {
                eprintln!("  {happened}");
            }
        }
        for happened in running.take_away(&teardown(green, kept)) {
            eprintln!("  {happened}");
        }
        if green || !kept {
            let _ = std::fs::remove_file(&key);
            let _ = std::fs::remove_file(key.with_extension("pub"));
        }
        verdict
    }

    /// Does this verdict keep its machine? The first failure of a run
    /// does, and `--keep` makes every one of them do. A machine that
    /// is about to be judged again on a fresh one does not: the report
    /// a person reads after a retry is the second machine's, so the
    /// second machine is the one that has to be standing.
    fn keeps(&self, green: bool, retrying: bool) -> bool {
        let mut kept = self
            .kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let first = !*kept;
        // A machine a fresh one is about to be judged in place of
        // keeps nothing, whatever else is true of it.
        let keeping = !retrying && keeps(green, first, self.keep);
        if keeping {
            *kept = true;
        }
        keeping
    }
}

/// What a failure leaves on a guest that is worth reading afterwards:
/// niwa's own state and journal, the config repository it was pointed
/// at, and the runner's own corner, which holds the call ledger, the
/// law diff and verdict and the scenario file itself.
fn artifacts(home: &Path, vm: &str) -> Vec<String> {
    [
        home.join(".local/state/niwa"),
        home.join(".config/niwa"),
        PathBuf::from(crate::machine::WORK).join(vm).join("drill"),
    ]
    .iter()
    .map(|path| path.display().to_string())
    .collect()
}

/// What the guest is asked for the address of the computer running
/// the drills: the gateway of its own default route, which on tart's
/// network is this computer.
const GATEWAY: &str = "route -n get default | awk '/gateway/ { print $2; exit }'";

/// The share every guest mounts the payload at. tart names a
/// read-only directory under this, and the name is the one
/// `vm::drive::run` gives it.
pub const SHARE: &str = "/Volumes/My Shared Files/payload";

/// The shim, beside the binary under test. The same `cargo build`
/// makes both.
const SHIM: &str = "niwa-drill-shim";

fn unlaid(detail: &str) -> String {
    format!(
        "✗ laying the payload every guest mounts\n  \
         {detail}\n  \
         build the workspace with cargo build, then run the drills again\n  \
         nothing was touched"
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn tier(world: World) -> Run {
        Run {
            world,
            keep: false,
            permits: Permits::new(2),
            kept: Mutex::new(false),
            images: None,
            payload: PathBuf::new(),
            keys: PathBuf::new(),
            release: None,
            nonce: AtomicU64::new(0),
        }
    }

    /// A run says out loud which scenarios it left alone. An empty
    /// green must never pass for a full one.
    #[test]
    fn a_scenario_of_the_other_world_is_skipped_with_the_reason() {
        let stub = tier(World::Stub);
        let real = tier(World::Real);
        let mut scenario = Scenario {
            id: "four-answers".to_string(),
            base: "lived-in".to_string(),
            only: World::Stub,
            world: Vec::new(),
            cites: Vec::new(),
            knobs: Vec::new(),
            retires: Vec::new(),
            residue: Vec::new(),
            steps: Vec::new(),
        };
        assert!(stub.elsewhere(&scenario).is_none());
        assert!(
            real.elsewhere(&scenario)
                .unwrap()
                .contains("the stub world's")
        );
        scenario.only = World::Real;
        assert!(real.elsewhere(&scenario).is_none());
        assert!(
            stub.elsewhere(&scenario)
                .unwrap()
                .contains("the real world's")
        );
    }

    /// One failure of a run is read on the machine it happened on,
    /// and the rest answer through their artifacts.
    #[test]
    fn the_first_failure_of_a_run_is_the_one_that_keeps_its_guest() {
        let run = tier(World::Real);
        assert!(!run.keeps(true, false));
        // The machine of a first attempt another one will answer for.
        assert!(!run.keeps(false, true));
        assert!(run.keeps(false, false));
        assert!(!run.keeps(false, false));
    }

    /// A failure's artifacts are niwa's state, the config repository
    /// and the runner's own corner, named where they stand on a guest.
    #[test]
    fn the_artifacts_are_named_where_they_stand_on_the_guest() {
        let held = artifacts(Path::new("/Users/admin"), "drill-x-1");
        assert_eq!(
            held,
            [
                "/Users/admin/.local/state/niwa",
                "/Users/admin/.config/niwa",
                "/private/tmp/niwa-drill/drill-x-1/drill",
            ]
        );
    }
}
