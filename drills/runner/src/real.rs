//! The real-world tier as a run sees it: which scenarios it is for,
//! the guest each one gets, and what happens to that guest afterwards.
//!
//! Everything a real-world run shares sits here. The two permits, the
//! payload every guest mounts, the keys, and whether a failure has
//! already kept its machine. A stub run holds a Run too, and judges
//! its scenarios through it, but reaches none of that machinery: the
//! stub world builds a directory and throws it away, laying no
//! payload, writing no key, and booting no guest.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::contract::Contracts;
use crate::execute::Verdict;
use crate::images::Images;
use crate::machine::{Guest, World};
use crate::scenario::Scenario;
use crate::vm::drive::{Permits, Pin, Running, keeps_machine, named};

/// What the person asked for on the command line.
pub struct Tier {
    pub world: World,
    /// How many guests may run at once. Two is what macOS allows.
    pub vms: usize,
    /// Keep every failed machine, not only the first.
    pub keep: bool,
    /// Run the cases on the machine this job holds rather than on
    /// clones of a pinned image. It is asked for out loud: the facts
    /// that mark a machine disposable are consulted here and nowhere
    /// else, and a real-world run that named none still demands a
    /// clone.
    pub runner: bool,
    /// The runner this job stands on and which of its slots this job
    /// is, as `drills matrix` named them. Every ledger line carries
    /// them, so a line says which machine wrote it without anybody
    /// reading the name of the artifact it arrived in.
    pub label: Option<String>,
    pub slot: usize,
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
    /// The version tart answered with. It is read once, because it is
    /// a property of this computer and every guest of this run was
    /// booted by it.
    tart: String,
    /// How far the runner image has moved past the list this batch is
    /// held to. It is read once and recorded on every line, because it
    /// is a property of the machine and not of a case.
    drift: Option<String>,
    /// The runner this batch stands on. A run with none clones a
    /// machine per case; a run with one has the machine already, and
    /// every case is a corner of it.
    marked: Option<crate::hosted::Marked>,
    /// What the runner image moves while nothing else is running. It
    /// is read once at the top of the run: every case of a batch is
    /// held to one list, because every case is on one machine.
    churn: Option<crate::machine::Churn>,
    /// No two clones of one run share a number, and a scenario judged
    /// on a second machine has two clones alive at once.
    nonce: AtomicU64,
    /// The runner and the slot this job is, on every ledger line.
    label: Option<String>,
    slot: usize,
}

/// Whether a second guest was spent on a scenario, and what it said.
///
/// A pass on a second machine is a pass and not the same pass, and a
/// failure on a second machine cost two guests. The run's last line
/// says either, because a run that quietly spent twice as long is a
/// run nobody can budget.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Again {
    /// One guest judged it.
    None,
    Passed,
    Failed,
}

/// What one scenario's guest goes through once its verdict is in.
///
/// The order is the meaning, and it is why this is a list rather than
/// two statements: the artifacts come off a failed guest before
/// anything stops it, because a guest that is already gone answers
/// nothing.
#[derive(Debug, PartialEq, Eq)]
enum Ending {
    /// Copy the journal, the state, the config and the ledger back
    /// under `target/drills/real/<scenario>/`.
    Pull,
    Take,
}

/// What happens to the guest a scenario was judged on.
fn ending(green: bool) -> Vec<Ending> {
    if green {
        return vec![Ending::Take];
    }
    vec![Ending::Pull, Ending::Take]
}

/// Where the real-world tier keeps what it makes, from the repository
/// root.
pub const UNDER: &str = "target/drills/real";

/// Where the stub world keeps its own ledger.
///
/// The two worlds write one file each and neither may write over the
/// other's: the join afterwards is what says which world diverged, and
/// a join of a file with itself says nothing.
const STUB: &str = "target/drills/stub";

impl Run {
    /// Read what a real-world run needs before any scenario starts.
    ///
    /// A stub run reads none of it. The refusals here are about this
    /// computer rather than about a scenario, so they come before the
    /// first machine is built.
    pub fn open(tier: &Tier, niwa: &Path, fresh: bool) -> Result<Self, String> {
        let under = Path::new(crate::REPO).join(UNDER);
        let mut held = Self {
            world: tier.world,
            keep: tier.keep,
            // Two cases at once on a runner would share one Homebrew
            // prefix and one set of managed preferences, and each
            // one's laws would read the other's work. A slot is a
            // sequence, so the batch tier takes one place.
            permits: Permits::new(if tier.runner { 1 } else { tier.vms }),
            kept: Mutex::new(false),
            images: None,
            payload: under.join("payload"),
            keys: under.join("keys"),
            release: None,
            tart: String::new(),
            drift: None,
            marked: None,
            churn: None,
            nonce: AtomicU64::new(0),
            label: tier.label.clone(),
            slot: tier.slot,
        };
        // The ledger is this run's own. A line left by the run before
        // it would read as a scenario this one judged. A replay is not
        // its own run: it re-judges one scenario a person is reading,
        // and clearing the ledger would throw away the run it belongs
        // to.
        let ledger = Path::new(crate::REPO).join(held.under());
        std::fs::create_dir_all(&ledger)
            .map_err(|error| unlaid(&format!("{} was not made: {error}", ledger.display())))?;
        if fresh {
            let _ = std::fs::remove_file(ledger.join(RAN));
        }
        if tier.world == World::Stub {
            return Ok(held);
        }
        if tier.runner {
            let marked = crate::hosted::marked(
                &crate::hosted::environment(),
                &|path| path.is_dir(),
                &crate::hosted::passwd,
            )?;
            held.churn = Some(crate::machine::Churn {
                file: crate::churn::runner(&marked.image_os),
                paths: crate::churn::hosted(Path::new(crate::REPO), &marked)?,
            });
            held.release = Some(crate::release::Serving::open(&under, niwa)?);
            // A drift is said once, where the job's own summary shows
            // it. Saying it per case would be one line per case about
            // one machine.
            held.drift = crate::churn::drift(Path::new(crate::REPO), &marked);
            if let Some(drift) = &held.drift {
                crate::hosted::summarised(&format!("\u{26a0} churn drift · {drift}"));
            }
            held.marked = Some(marked);
            return Ok(held);
        }
        held.images = Some(Images::load(Path::new(crate::REPO))?);
        held.release = Some(crate::release::Serving::open(&under, niwa)?);
        held.tart = tart()?;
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

    /// Where this world keeps what it makes, from the repository root.
    pub const fn under(&self) -> &'static str {
        match self.world {
            World::Stub => STUB,
            World::Real => UNDER,
        }
    }

    /// Do the cases of this run go one after another?
    ///
    /// A batch is a slot on one machine, and two cases at once there
    /// would read each other's work. Every other run gives each
    /// scenario a machine of its own, so they go at once.
    pub const fn sequential(&self) -> bool {
        self.marked.is_some()
    }

    /// The directory every guest mounts read-only.
    pub fn payload(&self) -> &Path {
        &self.payload
    }

    /// Where a guest's key pair stands.
    pub fn keys(&self) -> &Path {
        &self.keys
    }

    /// What the run says out loud when a second attempt answered.
    ///
    /// The two tiers spend different things on one: a guest is a
    /// second machine, and a runner is a fresh home on the one machine
    /// the job holds. A line that said "machine" on a runner would be
    /// naming something that never happened.
    pub const fn again(&self, again: Again) -> Option<&'static str> {
        match (self.marked.is_some(), again) {
            (_, Again::None) => None,
            (false, Again::Passed) => Some("  \u{26a0} passed on the second machine"),
            (false, Again::Failed) => Some("  \u{26a0} the second machine failed too"),
            (true, Again::Passed) => Some("  \u{26a0} passed in a fresh home on the same machine"),
            (true, Again::Failed) => Some("  \u{26a0} a fresh home on the same machine failed too"),
        }
    }

    /// Why this scenario is not this run's, if it is not.
    ///
    /// Only a scenario that names the other world is skipped. One that
    /// names no world runs here and in the other world too, and each
    /// world writes its own line for it.
    pub fn elsewhere(&self, scenario: &Scenario) -> Option<String> {
        if scenario.only.holds(self.world) {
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
    ) -> (Verdict, Again) {
        let started = Instant::now();
        if self.world == World::Stub {
            let verdict = crate::execute::scenario(
                scenario,
                source,
                niwa,
                contracts,
                self.world,
                crate::machine::Standing::Own,
            );
            self.ran(scenario, started.elapsed(), &verdict, Again::None);
            return (verdict, Again::None);
        }
        // The first machine of a scenario that may be judged again
        // keeps nothing: the report a person reads after a retry is
        // the second machine's, so the second machine is the one that
        // has to be standing when they go to read it.
        let first = self.once(scenario, source, niwa, contracts, true);
        let held = match &first {
            Verdict::Red(red) if red.may_retry => None,
            _ => Some((first, Again::None)),
        };
        let (verdict, again) = held.unwrap_or_else(|| {
            match self.once(scenario, source, niwa, contracts, false) {
                Verdict::Green(judged) => (Verdict::Green(judged), Again::Passed),
                // The second machine's report is the one a person
                // reads: it is the machine that is still standing.
                otherwise @ Verdict::Red(_) => (otherwise, Again::Failed),
            }
        });
        self.ran(scenario, started.elapsed(), &verdict, again);
        (verdict, again)
    }

    /// One line for one scenario this run judged, in the world's own
    /// ledger.
    ///
    /// A line on a screen scrolls away. What a scenario was judged on
    /// does not: the machine, the niwa that was installed, what it
    /// cost in wall clock, and whether it held. It is written best
    /// effort, because a ledger that could not be written must never
    /// stand in for the run that earned it.
    ///
    /// Both worlds write one, and each world writes its own file. What
    /// they are for is the join afterwards: one scenario green in the
    /// stub world and red in the real one is the real world diverging,
    /// and the other way round is a shim or a contract lying. Neither
    /// question can be asked of a ledger only the winners are in.
    ///
    /// The two real-world tiers pin their machines differently and each
    /// line says how its own was pinned. A clone is an image and the
    /// digest under it; a runner has no image to pin, so what it
    /// records is what the runner image says it is.
    ///
    /// `tries` is how many machines the verdict cost. A report that
    /// said only "red" would read the same for a case that failed once
    /// and a case that failed twice, and the second is the stronger
    /// claim.
    fn ran(&self, scenario: &Scenario, took: Duration, verdict: &Verdict, again: Again) {
        let niwa = self.release.as_ref().map(crate::release::Serving::version);
        let seconds = format!("{:.1}", took.as_secs_f64());
        let green = matches!(verdict, Verdict::Green(_));
        let tries = if again == Again::None { 1 } else { 2 };
        let line = match (self.world, self.marked.as_ref()) {
            // A stub machine is a temporary directory that is already
            // gone. There is nothing to pin and nothing to name.
            (World::Stub, _) => serde_json::json!({
                "scenario": scenario.id,
                "green": green,
                "seconds": seconds,
            }),
            (World::Real, Some(marked)) => serde_json::json!({
                "scenario": scenario.id,
                "green": green,
                "label": self.label,
                "slot": self.slot,
                "image": marked.image_os,
                "version": marked.image_version,
                "drift": self.drift,
                "niwa": niwa,
                "tries": tries,
                "seconds": seconds,
            }),
            (World::Real, None) => {
                let held = self
                    .images
                    .as_ref()
                    .and_then(|images| Some((images, images.state(&scenario.base)?)));
                let image = held.map_or_else(|| scenario.base.clone(), |(_, image)| image.name());
                // A derived image carries no digest of its own, and
                // what pins the operating system inside it is the base
                // it was built from. That is the digest a reader of
                // this line wants.
                let digest = held.and_then(|(images, image)| images.pinning(image));
                serde_json::json!({
                    "scenario": scenario.id,
                    "green": green,
                    "image": image,
                    "digest": digest,
                    "tart": self.tart,
                    "niwa": niwa,
                    "tries": tries,
                    "seconds": seconds,
                })
            }
        };
        self.wrote(&line);
    }

    /// One line for a case the deadline stopped before it started.
    ///
    /// It carries no verdict, because nothing judged it. The line is
    /// there so that the night can count what it did not reach: a case
    /// missing from the ledger reads the same as a case nobody ever
    /// generated.
    pub fn unstarted(&self, id: &str) {
        self.wrote(&serde_json::json!({
            "scenario": id,
            "started": false,
            "label": self.label,
            "slot": self.slot,
        }));
    }

    /// Append one line to this world's ledger, best effort. A ledger
    /// that could not be written must never stop the run that earned
    /// it.
    fn wrote(&self, line: &serde_json::Value) {
        use std::io::Write as _;
        let at = Path::new(crate::REPO).join(self.under()).join(RAN);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(at)
        {
            // Rendered whole, then written in one call. Two guests of
            // one run append to this file at once, and `writeln!` over
            // a Display makes a syscall per fragment: those interleave
            // into a torn line the night reads as neither verdict. One
            // `write_all` of a line this size lands whole.
            let _ = file.write_all(format!("{line}\n").as_bytes());
        }
    }

    /// One scenario on one guest, from the clone to the teardown.
    fn once(
        &self,
        scenario: &Scenario,
        source: &Path,
        niwa: &Path,
        contracts: &Contracts,
        may_retry: bool,
    ) -> Verdict {
        let unbooted = |happened: String| Verdict::unbooted(&scenario.id, source, &happened);
        if self.marked.is_some() {
            return self.slotted(scenario, source, niwa, contracts, may_retry);
        }
        let Some(images) = &self.images else {
            return unbooted("the run read no images at all".to_string());
        };
        let Some(image) = images.state(&scenario.base) else {
            return unbooted(format!(
                "no base state called \"{}\" is pinned",
                scenario.base
            ));
        };
        let churn = match crate::churn::load(Path::new(crate::REPO), images, image) {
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
        let running = match Running::boot(&pin, &name, &self.payload, &self.keys) {
            Ok(running) => running,
            Err(refused) => return unbooted(refused.happened().to_string()),
        };
        let home = PathBuf::from("/Users").join(&image.user);
        let host = running.host(&image.user);
        // The address a guest reaches this computer at is the gateway
        // of the network tart put the guest on, and the guest is what
        // knows it. A run that guessed would be guessing at the one
        // thing the fetch depends on.
        let release = match self.release.as_ref().map(|serving| {
            crate::vm::drive::asked(&host, &running.key, GATEWAY)
                .and_then(|answered| serving.reached(answered.trim()))
        }) {
            None => None,
            Some(Ok(release)) => Some(release),
            Some(Err(happened)) => {
                running.taken(false);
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
            churn: crate::machine::Churn {
                file: image.churn.clone(),
                paths: churn,
            },
            release,
        };
        let key = guest.key.clone();
        let verdict = crate::execute::scenario(
            scenario,
            source,
            niwa,
            contracts,
            self.world,
            crate::machine::Standing::Guest(guest),
        );
        let green = matches!(verdict, Verdict::Green(_));
        let kept = self.keeps(
            green,
            may_retry && matches!(&verdict, Verdict::Red(red) if red.may_retry),
        );
        let mut held = Some(running);
        for step in ending(green) {
            match step {
                Ending::Pull => {
                    let into = Path::new(crate::REPO).join(UNDER).join(&scenario.id);
                    let places = artifacts(&home, &PathBuf::from(crate::machine::WORK).join(&name));
                    if let Err(happened) = crate::vm::drive::pull(&host, &key, &places, &into) {
                        eprintln!("  {happened}");
                    }
                }
                // Taking the guest away is the end of it, so the
                // machine is handed over rather than borrowed.
                Ending::Take => {
                    if let Some(running) = held.take() {
                        running.taken(kept);
                    }
                }
            }
        }
        verdict
    }

    /// One case in a slot, on the machine the job already holds.
    ///
    /// Nothing is cloned, booted or taken away: the job is the
    /// machine. What a case gets of its own is a home and a corner,
    /// and a case that failed leaves both where the job's own upload
    /// finds them. The place is still taken, because the cases of a
    /// slot run one after another.
    fn slotted(
        &self,
        scenario: &Scenario,
        source: &Path,
        niwa: &Path,
        contracts: &Contracts,
        is_first_attempt: bool,
    ) -> Verdict {
        let unbuilt = |happened: String| Verdict::unbooted(&scenario.id, source, &happened);
        let (Some(marked), Some(churn)) = (self.marked.as_ref(), self.churn.as_ref()) else {
            return unbuilt("the run read no runner at all".to_string());
        };
        let _permit = self.permits.take();
        // A case judged again gets a home no case has lived in, which
        // is what the nonce is for: the second attempt is a fresh
        // home on the same machine.
        let case = format!(
            "{}-{}",
            scenario.id,
            self.nonce.fetch_add(1, Ordering::Relaxed)
        );
        // The serving computer is this one, so a case reaches it at
        // the loopback and the listener stands there and nowhere else.
        let release = match self
            .release
            .as_ref()
            .map(|serving| serving.reached(LOOPBACK))
        {
            None => None,
            Some(Ok(release)) => Some(release),
            Some(Err(happened)) => return unbuilt(happened),
        };
        let slot = crate::machine::Slot {
            case,
            temp: marked.temp.clone(),
            under: marked.home.clone(),
            by: marked.by.clone(),
            churn: churn.clone(),
            release,
        };
        let places = artifacts(&slot.home(), &slot.root());
        let verdict = crate::execute::scenario(
            scenario,
            source,
            niwa,
            contracts,
            self.world,
            crate::machine::Standing::Slot(slot),
        );
        // A first attempt a fresh home is about to answer for leaves
        // nothing behind. Copying its artifacts would overwrite the
        // ones the retry leaves, and the report a person reads after a
        // retry is the second home's.
        let retrying = is_first_attempt && matches!(&verdict, Verdict::Red(red) if red.may_retry);
        if !retrying
            && matches!(verdict, Verdict::Red(_))
            && let Err(happened) = copied(
                &places,
                &Path::new(crate::REPO).join(UNDER).join(&scenario.id),
            )
        {
            eprintln!("  {happened}");
        }
        verdict
    }

    /// Does this verdict keep its machine? The first failure of a run
    /// does, and `--keep` makes every one of them do. A machine that
    /// is about to be judged again on a fresh one does not: the report
    /// a person reads after a retry is the second machine's, so the
    /// second machine is the one that has to be standing.
    fn keeps(&self, green: bool, is_first_attempt: bool) -> bool {
        let mut kept = self
            .kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let first = !*kept;
        // A machine a fresh one is about to be judged in place of
        // keeps nothing, whatever else is true of it.
        let keeping = !is_first_attempt && keeps_machine(green, first, self.keep);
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
fn artifacts(home: &Path, root: &Path) -> Vec<String> {
    [
        home.join(".local/state/niwa"),
        home.join(".config/niwa"),
        root.join("drill"),
    ]
    .iter()
    .map(|path| path.display().to_string())
    .collect()
}

/// Copy what a failure left on this machine into the tier's own
/// directory, so the job that uploads the artifacts finds it in one
/// place.
///
/// It is the batch tier's answer to `vm::drive::pull`: the same paths
/// and the same full-path layout, with no connection in the middle. A
/// path the scenario never made is not an error, and what it proves is
/// that the verb never got that far.
fn copied(places: &[String], into: &Path) -> Result<(), String> {
    let uncopied = |detail: String| format!("the artifacts were not copied: {detail}");
    let held: Vec<String> = places
        .iter()
        .filter(|place| Path::new(place).exists())
        .map(|place| crate::transport::quoted(place))
        .collect();
    if held.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(into).map_err(|error| uncopied(error.to_string()))?;
    let mut command = std::process::Command::new("/bin/sh");
    // The second tar is what lays the paths out under `into` with the
    // full path each one had on the machine, which is the layout the
    // clone tier's own pull leaves. Two tiers whose artifacts read
    // differently would need two readers.
    //
    // The archive is the runner's own: the first tar packs the paths in
    // `places`, which the runner named, so the second tar extracts
    // nothing a scenario chose. tar strips the leading slash, so every
    // member lands under `into` and none reaches back out of it.
    command.arg("-c").arg(format!(
        "/usr/bin/tar cf - {} | /usr/bin/tar xf - -C {}",
        held.join(" "),
        crate::transport::quoted(&into.display().to_string())
    ));
    let transcript = crate::spawn::piped(command, None, COPYING)
        .map_err(|trouble| uncopied(trouble.happened))?;
    if transcript.code == 0 {
        return Ok(());
    }
    Err(uncopied(format!("tar exited {}", transcript.code)))
}

/// How long the artifacts of one failed case may take to copy. They
/// are a journal, a state directory and a config repository on the
/// same disk, which is seconds of work; a minute is past any of it and
/// ends a copy that wedged.
const COPYING: Duration = Duration::from_mins(1);

/// The address a case on the runner reaches the serving computer at.
/// The computer is the same one, and the listener stands on the
/// loopback and nowhere else: a port on every interface would be a
/// port on GitHub's network.
const LOOPBACK: &str = "127.0.0.1";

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

/// Where a run writes down what it proved, from the tier's own
/// directory. One line per scenario, so the file reads as a ledger
/// rather than as a document to parse whole.
pub const RAN: &str = "ran.json";

/// How long `tart --version` may take. It prints a word and exits, so
/// thirty seconds is far past that and ends a tart that has wedged.
const ASKING: Duration = Duration::from_secs(30);

/// The version tart answered with.
///
/// `doctor` holds it against the pin. A run records what it was
/// actually booted by, because a ledger that named the pin would be
/// naming this tree rather than this computer.
fn tart() -> Result<String, String> {
    let unread = |detail: &str| {
        crate::report::refusal(
            "reading the version of tart",
            detail,
            &format!(
                "run {} doctor, which checks tart before anything boots",
                crate::report::DRILLS
            ),
        )
    };
    crate::spawn::ran(crate::vm::tart(&crate::vm::version()), None, ASKING)
        .map(|text| crate::vm::spoken(&text))
        .map_err(|failed| {
            if failed.happened.is_empty() {
                unread(&format!("tart exited {}", failed.code))
            } else {
                unread(&failed.happened)
            }
        })
}

fn unlaid(detail: &str) -> String {
    crate::report::refusal(
        "laying the payload every guest mounts",
        detail,
        "build the workspace with cargo build, then run the drills again",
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
            tart: String::new(),
            drift: None,
            marked: None,
            churn: None,
            nonce: AtomicU64::new(0),
            label: None,
            slot: 0,
        }
    }

    /// A failed guest answers for itself before anything stops it: a
    /// guest that is already gone answers nothing. A green one leaves
    /// nothing worth reading.
    #[test]
    fn the_artifacts_come_off_a_failure_before_it_is_taken_away() {
        assert_eq!(ending(false), [Ending::Pull, Ending::Take]);
        assert_eq!(ending(true), [Ending::Take]);
    }

    /// A run says out loud which scenarios it left alone. An empty
    /// green must never pass for a full one. Only a scenario of the
    /// other world is left alone: one that names no world is both
    /// runs', and each of them judges it.
    #[test]
    fn a_scenario_of_the_other_world_is_skipped_with_the_reason() {
        let stub = tier(World::Stub);
        let real = tier(World::Real);
        let mut scenario = Scenario {
            id: "four-answers".to_string(),
            base: "lived-in".to_string(),
            only: crate::machine::Worlds::Stub,
            world: Vec::new(),
            cites: Vec::new(),
            needs: Vec::new(),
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
        scenario.only = crate::machine::Worlds::Real;
        assert!(real.elsewhere(&scenario).is_none());
        assert!(
            stub.elsewhere(&scenario)
                .unwrap()
                .contains("the real world's")
        );
        scenario.only = crate::machine::Worlds::Both;
        assert!(stub.elsewhere(&scenario).is_none());
        assert!(real.elsewhere(&scenario).is_none());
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
        let held = artifacts(
            Path::new("/Users/admin"),
            Path::new("/private/tmp/niwa-drill/drill-x-1"),
        );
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
