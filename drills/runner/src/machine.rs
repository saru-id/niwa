//! The machine one scenario runs on, and the transport that reaches
//! it.
//!
//! Nothing here may reach the developer's machine. Every command a
//! scenario runs is built here, and the build clears the environment
//! first, so no stray variable can point a tool at the real home.
//!
//! A machine answers questions about itself through `probe.rs`, and
//! the transport decides who runs that code: this process for a
//! machine on this computer, the shim for one at the far end of an
//! ssh connection. The answers are the same bytes either way, which
//! is what makes "the scenario cannot tell" true.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use clap::ValueEnum;
use tempfile::TempDir;

use crate::contract::Contracts;
use crate::inventory::{Behaving, HAND, KILL, TAKEN, WOUND_READY, WOUND_RELEASED};
use crate::probe::{Mark, Request, Response, Root, Stat};

/// The machine the scenarios are run against.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum World {
    Stub,
    Real,
}

/// The worlds one scenario runs in.
///
/// A scenario that names a world runs in that one alone. A scenario
/// that names none runs in both: what it claims is about niwa rather
/// than about a machine, and both machines have to answer for it. The
/// join between the two ledgers is what the second reading is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Worlds {
    Stub,
    Real,
    Both,
}

impl Worlds {
    /// Does this scenario run in that world?
    pub const fn holds(self, world: World) -> bool {
        matches!(
            (self, world),
            (Self::Both, _) | (Self::Stub, World::Stub) | (Self::Real, World::Real)
        )
    }
}

/// Where this machine keeps what a scenario reaches.
///
/// A stub machine is a temporary directory and every place is under
/// it. A real machine has the places macOS gives it, and the runner's
/// own corner sits outside the home so that nothing a law reads is
/// the runner's bookkeeping.
struct Places {
    /// The stub world's own directory, held so it lives as long as
    /// the machine does. A real machine's work root is nobody's to
    /// drop.
    own: Option<TempDir>,
    /// The runner's own corner: the control directory, the payload,
    /// the shims and the temporary directory sit under this.
    root: PathBuf,
    home: PathBuf,
    /// Where a release binary lands. On a real machine that is the
    /// place the installer writes to, and it is inside the home.
    bin: PathBuf,
    brew: PathBuf,
    managed: PathBuf,
    /// The bin this machine's PATH starts with, holding one symlink
    /// to the shim per tool the contracts cover.
    tools: PathBuf,
    /// The binary this machine's verbs run, standing on the machine
    /// wherever it could be put there.
    niwa: PathBuf,
}

/// How the runner reaches the machine.
///
/// A vanilla guest carries no agent of its own, so the far end is
/// ssh and nothing else.
pub enum Transport {
    Local,
    Ssh {
        /// `user@address`, as ssh takes it.
        host: String,
        /// The private key the runner authenticates with. It is the
        /// only credential: the guest takes no password.
        key: PathBuf,
        /// The machine's own corner of the guest's disk. Everything
        /// the runner put there stands under it, the shim among
        /// them, and every command the runner runs starts there.
        work: PathBuf,
    },
}

/// What attests the machine can be thrown away when the scenario is
/// done with it.
///
/// A machine nothing attests for is one a drill must not touch: the
/// rule that tests never reach the real home rests on the machine
/// being disposable, not on the scenario meaning well.
pub enum Disposal {
    /// A clone this run made and will delete, named so a report and a
    /// person's own `tart` can find it.
    Cloned {
        /// What a person retypes to reach the machine again, once a
        /// failure has kept it. It names the clone, which is how a
        /// person's own `tart` finds it.
        reached: String,
    },
    /// The job's own machine, which the facts `hosted.rs` reads mark
    /// as GitHub's to throw away.
    Marked {
        /// What a report says in place of a command. A kept clone
        /// stands and answers; this machine is gone by the time
        /// anybody reads the report.
        by: String,
    },
    /// Nothing attests it.
    None,
}

/// How long a step of each kind may take on this machine.
///
/// The two worlds are different machines and the numbers are the
/// machine's, not the runner's. A stub step answers at once because
/// every tool it reaches is a shim; a real step runs the tool, over a
/// connection, on a computer that is virtual. A scenario that named
/// its own deadline keeps it in both worlds.
pub struct Deadlines {
    pub run: Duration,
    pub hand: Duration,
    pub install: Duration,
    /// How long one verb the law pass injects may take. It is a verb
    /// like any other, and it runs on a machine a whole scenario has
    /// already moved.
    pub injected: Duration,
}

/// The stub world's numbers. Every tool it reaches is a shim that
/// answers in milliseconds, so these are not budgets but hang
/// ceilings: a run that has not answered in thirty seconds, a hand
/// command in ten, an injected verb in twenty, or an installer in a
/// minute has wedged rather than worked. They are far under the real
/// world's so a stub gate fails fast.
const STUB: Deadlines = Deadlines {
    run: Duration::from_secs(30),
    hand: Duration::from_secs(10),
    install: Duration::from_mins(1),
    injected: Duration::from_secs(20),
};

/// The real world's numbers.
///
/// A verb on a guest walks a real home over a real filesystem, and
/// the answer crosses an ssh connection: five minutes is far past the
/// slowest verb the catalog has and short of a run that has wedged. A
/// hand command lays a few files, which a real filesystem does in
/// seconds rather than in milliseconds.
///
/// The installer's own longest wait is the Command Line Tools: on a
/// machine without them install.sh sleeps in ten-second steps until an
/// hour has passed (`-ge 3600`). The drill image ships the tools, so
/// `xcode-select -p` answers and that hour never runs. What is left is
/// two curl fetches, each capped by its own `--max-time` — the archive
/// at 300 seconds and the checksum at 60 — and the `niwa apply` the
/// installer ends with on a machine that has a config, held to the run
/// deadline of five minutes. Those sum to eleven minutes; twelve is
/// that with room over it.
const REAL: Deadlines = Deadlines {
    run: Duration::from_mins(5),
    hand: Duration::from_mins(2),
    install: Duration::from_mins(12),
    injected: Duration::from_mins(5),
};

/// How long one exchange with the far end may take.
///
/// A probe walks the guest's own disk and only its answer crosses the
/// wire, and a payload file is a few megabytes. A minute is far past
/// either and short of a connection that has wedged.
const REACH: Duration = Duration::from_mins(1);

/// A machine at the far end, as the tart adapter hands it over.
///
/// Everything here is read off a guest that is already up: the clone
/// it is, the address it answered on, the key it took, and the share
/// the payload arrived through.
#[derive(Clone)]
pub struct Guest {
    pub vm: String,
    /// `user@address`, as ssh takes it.
    pub host: String,
    /// The private key the runner authenticates with.
    pub key: PathBuf,
    /// The home the guest's own account has.
    pub home: PathBuf,
    /// The payload share, as the guest sees it. It is read-only, so
    /// what a scenario runs is copied off it and never run from it.
    pub payload: PathBuf,
    /// The paths this guest's operating system moves while nothing
    /// else is running, harvested and frozen against the image pin.
    pub churn: Churn,
    /// The release this run serves, at the address this guest reaches
    /// the serving computer at. A run that serves none has none.
    pub release: Option<crate::release::Release>,
}

/// One case's own corner of a job's machine, as the hosted adapter
/// hands it over.
///
/// A slot is a sequence of cases on one machine. Nothing is cloned and
/// nothing is booted: what a case gets of its own is a home and a
/// corner, and the system under them is shared with every case in the
/// slot. The laws mark before and after each case, so what an earlier
/// case left in the system cancels out of the diff.
pub struct Slot {
    /// The case, which is what its home and its corner are named
    /// after.
    pub case: String,
    /// `$RUNNER_TEMP`: the directory the job's own cleanup takes away.
    pub temp: PathBuf,
    /// The account the job runs as.
    pub under: PathBuf,
    /// What attests the machine can be thrown away.
    pub by: String,
    /// The paths this runner image moves while nothing else is
    /// running, harvested and frozen against its `ImageOS`.
    pub churn: Churn,
    /// The release this run serves, at the address a case on this
    /// machine reaches it at, which is the loopback.
    pub release: Option<crate::release::Release>,
}

impl Slot {
    /// The home this case lives in. It stands under the account the
    /// job runs as, and not under the corner: a home somewhere no
    /// person's home could be is a home no verb is measured in.
    pub fn home(&self) -> PathBuf {
        self.under.join(CASES).join(&self.case).join("home")
    }

    /// The runner's own corner for this case, under the directory the
    /// job's own cleanup takes away.
    pub fn root(&self) -> PathBuf {
        self.temp.join(CORNER).join(&self.case)
    }
}

/// Where the machine one scenario runs on stands.
///
/// The three are the three tiers: a directory on this computer, a
/// clone at the far end of an ssh connection, and one case's corner of
/// a machine GitHub throws away.
pub enum Standing {
    /// A temporary directory on this computer. Nothing attests it, so
    /// the real world refuses it before anything is built.
    Own,
    Guest(Guest),
    Slot(Slot),
}

impl Standing {
    /// What this machine's operating system moves on its own. A
    /// machine on this computer has an operating system above it and
    /// none of its own.
    fn churn(&self) -> Option<Churn> {
        match self {
            Self::Own => None,
            Self::Guest(guest) => Some(guest.churn.clone()),
            Self::Slot(slot) => Some(slot.churn.clone()),
        }
    }

    /// Where this machine fetches the release the run serves.
    fn release(&self) -> Option<crate::release::Release> {
        match self {
            Self::Own => None,
            Self::Guest(guest) => guest.release.clone(),
            Self::Slot(slot) => slot.release.clone(),
        }
    }

    /// The read-only share the payload arrived through. Only a machine
    /// at the far end has one: the other two are on the computer the
    /// payload was built on.
    fn share(&self) -> Option<PathBuf> {
        match self {
            Self::Guest(guest) => Some(guest.payload.clone()),
            Self::Own | Self::Slot(_) => None,
        }
    }

    /// What attests this machine can be thrown away.
    fn disposal(&self) -> Disposal {
        match self {
            Self::Own => Disposal::None,
            Self::Guest(guest) => Disposal::Cloned {
                reached: format!(
                    "tart run {}, then ssh -i {} {}",
                    guest.vm,
                    guest.key.display(),
                    guest.host
                ),
            },
            Self::Slot(slot) => Disposal::Marked {
                by: slot.by.clone(),
            },
        }
    }
}

/// What one image's operating system moves while nothing else is
/// running, and where that reading is frozen.
///
/// The file travels with the paths because a machine that moved
/// outside the list has to say which list it was held to.
#[derive(Clone)]
pub struct Churn {
    /// The list's name under `drills/churn/`.
    pub file: String,
    pub paths: Vec<String>,
}

/// Everything the machine holds, in the two parts a law keeps apart.
pub struct Marked {
    /// The machine as a law reads it. What the frozen list names is
    /// not in here.
    pub held: Mark,
    /// The paths the frozen list named. They are kept rather than
    /// dropped, so a machine that moved can still be told apart into
    /// the operating system's work and everything else.
    pub churn: Mark,
}

pub struct Machine {
    places: Places,
    transport: Transport,
    disposal: Disposal,
    /// The environment every command on this machine runs under, over
    /// and above the places it points at.
    knobs: Vec<(String, String)>,
    /// The paths this machine's operating system moves on its own. A
    /// stub machine has an operating system above it and none of its
    /// own, so it has no list.
    churn: Option<Churn>,
    /// Where this machine fetches the release the run serves, when
    /// the run serves one.
    release: Option<crate::release::Release>,
}

impl Machine {
    /// A home, a bin holding the tools the contracts cover, and the
    /// directories niwa's environment variables point at.
    ///
    /// A guest is a machine somebody else booted and will delete, and
    /// a slot is one case's corner of a machine GitHub throws away.
    /// Standing on neither, this is a temporary directory on this
    /// computer, which the real world refuses before it builds
    /// anything.
    pub fn new(
        id: &str,
        contracts: &Contracts,
        behaviors: Vec<Behaving>,
        niwa: &Path,
        knobs: &[(String, String)],
        world: World,
        standing: Standing,
    ) -> Result<Self, String> {
        let churn = standing.churn();
        let release = standing.release();
        let share = standing.share();
        let disposal = standing.disposal();
        // Nothing attests a directory on this computer can be thrown
        // away. The refusal comes before anything is built.
        if let Some(refusal) = undisposable(world, &disposal) {
            return Err(refusal);
        }
        let unbuilt = |error: std::io::Error| format!("the machine was not built: {error}");
        let (places, transport) = match standing {
            Standing::Own => {
                let own = tempfile::Builder::new()
                    .prefix(&format!("drill-{id}-"))
                    .tempdir()
                    .map_err(unbuilt)?;
                let root = own.path().to_path_buf();
                let places = Places {
                    home: root.join("home"),
                    bin: root.join("bin"),
                    brew: root.join("brew"),
                    managed: root.join("managed"),
                    tools: root.join("bin"),
                    niwa: root.join("bin/niwa"),
                    own: Some(own),
                    root,
                };
                (places, Transport::Local)
            }
            // A case's corner goes under the directory the job's own
            // cleanup takes away, and its home goes under the account
            // the job runs as: a home inside the corner would be a
            // home no verb could reach the way a person's is.
            Standing::Slot(slot) => {
                let root = slot.root();
                let home = slot.home();
                let places = Places {
                    own: None,
                    bin: home.join(".local/bin"),
                    brew: PathBuf::from(BREW),
                    managed: PathBuf::from(MANAGED),
                    tools: root.join("bin"),
                    niwa: home.join(".local/bin/niwa"),
                    home,
                    root,
                };
                (places, Transport::Local)
            }
            Standing::Guest(guest) => {
                // The runner's corner is outside the home on purpose:
                // a law walks the home, and the ledger and the payload
                // are the observer's rather than the machine's.
                let root = PathBuf::from(WORK).join(&guest.vm);
                let places = Places {
                    own: None,
                    home: guest.home.clone(),
                    bin: guest.home.join(".local/bin"),
                    brew: PathBuf::from(BREW),
                    managed: PathBuf::from(MANAGED),
                    tools: root.join("bin"),
                    // A real machine runs the binary where a real
                    // install puts it, so `niwa uninstall` removes
                    // the file a person's own would.
                    niwa: guest.home.join(".local/bin/niwa"),
                    root,
                };
                let transport = Transport::Ssh {
                    host: guest.host,
                    key: guest.key,
                    work: places.root.clone(),
                };
                (places, transport)
            }
        };
        let machine = Self {
            places,
            transport,
            disposal,
            // The scenario's own come last, so one that names a knob
            // every machine sets says what its machine sets it to.
            // The clocks the contracts compress are the stub world's:
            // a real machine is measured as it runs, and a verb told
            // to hurry is a verb nobody watched. A scenario's own
            // knobs stand in both worlds, because a scenario that
            // names one asked for it out loud.
            knobs: contracts
                .knobs()
                .filter_map(|knob| Some((knob.name.clone(), knob.value.clone()?)))
                .take(if world == World::Real { 0 } else { usize::MAX })
                .chain(knobs.iter().cloned())
                .collect(),
            churn,
            release,
        };
        match (&machine.transport, share) {
            (Transport::Local, _) => {
                // The bin the binary stands in is the tools bin on a
                // machine that is one directory, and the home's own on
                // a slot, where a real install would put it. Making
                // both is one line and never two lists that drift.
                for directory in [
                    machine.home().to_path_buf(),
                    machine.places.bin.clone(),
                    machine.places.tools.clone(),
                    machine.places.root.join("tmp"),
                    machine.places.managed.clone(),
                ] {
                    std::fs::create_dir_all(&directory).map_err(unbuilt)?;
                }
                contracts.plant(&machine.places.root)?;
                stand_in(&machine.places.bin, niwa)?;
            }
            (Transport::Ssh { work, .. }, Some(share)) => {
                let script = planting(&machine.places, &shim(work), &share, contracts.linked());
                machine.transport.arrange(&script)?;
            }
            (Transport::Ssh { .. }, None) => {
                return Err("the machine is at the far end and named no payload".to_string());
            }
        }
        machine.tell_the_shims(contracts, behaviors, world)?;
        Ok(machine)
    }

    /// What this machine's shims read, which is what decides who
    /// answers a call.
    ///
    /// A stub machine takes the compiled contracts, and its shims
    /// answer from them. On a real machine the tools are the real
    /// ones: the shim writes the call down and hands it over, because
    /// nothing there could be answered from a fixture when the
    /// machine the fixture describes exists. The contracts still hold
    /// every call it made, after the run, where `execute::unheld`
    /// reads the ledger the shims left.
    fn tell_the_shims(
        &self,
        contracts: &Contracts,
        behaviors: Vec<Behaving>,
        world: World,
    ) -> Result<(), String> {
        match world {
            World::Stub => self.send(
                contracts.inventory(behaviors)?.as_bytes(),
                &self.control().join("inventory.json"),
            ),
            World::Real => self.send(
                self.recording()?.as_bytes(),
                &self.control().join("record.json"),
            ),
        }
    }

    /// What puts this machine's shims in record mode: the shim itself,
    /// and the binary a call to niwa's own name would be handed to.
    fn recording(&self) -> Result<String, String> {
        serde_json::to_string(&crate::inventory::Record {
            niwa: spelled(self.niwa()),
            shim: spelled(&shim(self.root())),
        })
        .map_err(|error| format!("the machine's record mode did not render: {error}"))
    }

    /// The step the machine is on, and the call the step is killed
    /// after. The shim reads both per invocation, so a behavior
    /// covers one step and healing is that step passing.
    ///
    /// The wound is cleared before every step, including the one that
    /// arms it: the numbers a run's calls take are that run's own, so
    /// a step never counts from where the step before it stopped.
    pub fn at_step(&self, number: usize, kill: Option<u32>, hand: bool) -> Result<(), String> {
        let control = self.control();
        // The marker says whether this step is the scenario's own hand,
        // and it is set for every step, so a hand step before this one
        // never leaves a call of this one reading as the scenario's.
        let mark = if hand { "1" } else { "" };
        // A wound is refused when the scenario is read, so a machine
        // at the far end has none to clear and none to arm. The step
        // and the hand marker are the whole of what it needs.
        if let Transport::Ssh { .. } = self.transport {
            if kill.is_some() {
                return Err("a wound was armed on a machine at the far end".to_string());
            }
            self.send(number.to_string().as_bytes(), &control.join("step"))?;
            return self.send(mark.as_bytes(), &control.join(HAND));
        }
        let unwound = |error: std::io::Error| format!("the wound was not cleared: {error}");
        for path in [WOUND_READY, WOUND_RELEASED, KILL] {
            match std::fs::remove_file(control.join(path)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(unwound(error)),
            }
        }
        match std::fs::remove_dir_all(control.join(TAKEN)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(unwound(error)),
        }
        if let Some(kill) = kill {
            std::fs::write(control.join(KILL), kill.to_string())
                .map_err(|error| format!("the wound was not armed: {error}"))?;
        }
        std::fs::write(control.join(HAND), mark)
            .map_err(|error| format!("the hand marker was not written: {error}"))?;
        std::fs::write(control.join("step"), number.to_string())
            .map_err(|error| format!("the step was not written: {error}"))
    }

    pub fn home(&self) -> &Path {
        &self.places.home
    }

    /// The runner's own corner of the machine. Everything the
    /// environment points at that is not one of the machine's own
    /// places sits under this.
    pub fn root(&self) -> &Path {
        &self.places.root
    }

    /// The places a mark walks, and how deep each one goes.
    ///
    /// A stub machine is four directories under one root, and every
    /// one of them is small enough to walk whole. A real machine's
    /// places are the operating system's, and two of them are only
    /// readable at a depth: `/opt/homebrew` is a hundred thousand
    /// files, and what a law is about is which formulae and casks
    /// stand in it.
    ///
    /// A real machine's places overlap where a stub machine's do not:
    /// the release bin stands inside the home. The home hands that
    /// subtree to the bin's own root, so every change under it is one
    /// key, spelled `[bin]/…`.
    pub fn roots(&self) -> Vec<Root> {
        let root = |place: &Path, shown: &str, depth: Option<usize>, apart: &[&Path]| Root {
            place: spelled(place),
            shown: shown.to_string(),
            depth,
            apart: apart.iter().copied().map(spelled).collect(),
        };
        if self.places.own.is_some() {
            return vec![
                root(self.home(), "~", None, &[]),
                root(&self.places.bin, "[bin]", None, &[]),
                root(&self.places.brew, "[brew]", None, &[]),
                root(&self.places.managed, "[managed]", None, &[]),
            ];
        }
        let mut roots = vec![
            root(self.home(), "~", None, &[&self.places.bin]),
            root(&self.places.bin, "[bin]", None, &[]),
            root(&self.places.brew, "[brew]", Some(BREW_DEPTH), &[]),
            root(&self.places.managed, "[managed]", Some(MANAGED_DEPTH), &[]),
        ];
        // Two files a declaration edits, in directories the rest of
        // which is the system's own. A root that walked either
        // directory would read the system changing and call it niwa.
        for named in NAMED {
            roots.push(root(Path::new(named), named, None, &[]));
        }
        roots
    }

    /// How long a step of each kind may take here.
    pub const fn deadlines(&self) -> &'static Deadlines {
        if self.places.own.is_some() {
            &STUB
        } else {
            &REAL
        }
    }

    /// Is the binary this machine's verbs run still standing?
    ///
    /// A scenario that uninstalled niwa left none, and the question
    /// is about the machine rather than about this computer, so the
    /// machine is what answers it.
    pub fn has_niwa(&self) -> bool {
        self.stat(self.niwa()).is_ok()
    }

    /// The release this machine can fetch, when the run serves one.
    ///
    /// It is the run's own: the archive is built from the binary
    /// under test and served over HTTP from the computer running the
    /// drills, and the address in it is the one this machine reaches
    /// that computer at.
    pub const fn release(&self) -> Option<&crate::release::Release> {
        self.release.as_ref()
    }

    /// Where the shims read the contracts and write what they did.
    pub fn control(&self) -> PathBuf {
        self.root().join("drill")
    }

    /// Where the runner puts what the machine has to run and niwa did
    /// not build. The installer is the one such file.
    ///
    /// It is outside the roots a mark walks, so nothing a law reads
    /// moves because the runner laid a file on the machine.
    pub fn payload(&self) -> PathBuf {
        self.root().join("payload")
    }

    /// Leave the machine standing, and say where a person finds it. A
    /// failure is worth reading in the state that produced it, so
    /// nothing is swept away first.
    ///
    /// A clone is not deleted here. The run's own teardown decides
    /// which failure keeps its guest, because only the run knows
    /// which failure was the first.
    pub fn keep(self) -> String {
        match self.disposal {
            Disposal::Cloned { reached } | Disposal::Marked { by: reached } => reached,
            Disposal::None => {
                let root = self.places.root.clone();
                if let Some(own) = self.places.own {
                    return own.keep().display().to_string();
                }
                root.display().to_string()
            }
        }
    }

    /// The binary this machine's verbs run.
    pub fn niwa(&self) -> &Path {
        &self.places.niwa
    }

    /// One niwa command, wired to this machine and nothing else.
    pub fn command(&self) -> Command {
        self.transport
            .spawn(self.niwa(), &[], &self.wiring(), self.root())
    }

    /// One command the scenario runs by its own hand.
    ///
    /// The runner writes the hand marker into the control directory
    /// before this step, so a shim this command reaches marks its ledger
    /// line as the scenario's own and `expect.calls` counts what niwa
    /// asked for and not what the scenario did to the machine around it.
    pub fn shell(&self, command: &str) -> Command {
        self.transport.spawn(
            Path::new("/bin/sh"),
            &["-c", command],
            &self.wiring(),
            self.root(),
        )
    }

    /// One script the machine runs as work of its own, under `knobs`
    /// on top of the environment every command here gets.
    ///
    /// It carries no hand mark. The installer is not niwa and it is
    /// not the scenario's own hand either: what it asks the machine
    /// for is niwa's day one, and the contracts answer for it the way
    /// they answer for a verb.
    pub fn script(&self, script: &Path, args: &[&str], knobs: &[(String, String)]) -> Command {
        let mut wiring = self.wiring();
        for (name, value) in knobs {
            wiring.push((name.clone(), value.into()));
        }
        let named = script.display().to_string();
        let mut told = vec![named.as_str()];
        told.extend_from_slice(args);
        self.transport
            .spawn(Path::new("/bin/sh"), &told, &wiring, self.root())
    }

    /// Put these bytes on the machine, making the directories above
    /// them.
    pub fn send(&self, bytes: &[u8], to: &Path) -> Result<(), String> {
        self.transport.send(bytes, to)
    }

    /// Everything the machine holds, in the two parts a law keeps
    /// apart.
    ///
    /// The paths the operating system moves on its own are taken out
    /// here rather than in front of each law, so every law reads one
    /// machine and there is one place the two lists meet. They are
    /// set aside rather than dropped: a machine that moved is either
    /// the operating system doing what the frozen list says it does,
    /// or something nobody wrote down, and the runner has to be able
    /// to say which.
    pub fn mark(&self) -> Result<Marked, String> {
        let answered = match self.ask(&Request::Mark {
            roots: self.roots(),
        }) {
            Response::Mark(answered) => answered,
            otherwise => return Err(unanswered(&otherwise)),
        };
        let listed = self.churn.as_ref().map(|churn| churn.paths.as_slice());
        answered.map(|held| {
            let (churn, held) = held
                .into_iter()
                .partition(|(path, _)| crate::churn::covers(listed.unwrap_or_default(), path));
            Marked { held, churn }
        })
    }

    /// The frozen list this machine is held to, when it has one.
    pub const fn churn(&self) -> Option<&Churn> {
        self.churn.as_ref()
    }

    /// What stands at one path on the machine.
    pub fn stat(&self, path: &Path) -> Result<Stat, String> {
        match self.ask(&Request::Stat {
            path: spelled(path),
        }) {
            Response::Stat(answered) => answered,
            otherwise => Err(unanswered(&otherwise)),
        }
    }

    /// What one file on the machine holds, or `None` when nothing
    /// stands there. A read that failed for any other reason is the
    /// error.
    pub fn text(&self, path: &Path) -> Result<Option<String>, String> {
        match self.ask(&Request::Text {
            path: spelled(path),
        }) {
            Response::Text(answered) => answered,
            otherwise => Err(unanswered(&otherwise)),
        }
    }

    /// The first file under one directory on the machine holding the
    /// needle.
    pub fn holder(&self, path: &Path, needle: &str) -> Result<Option<String>, String> {
        match self.ask(&Request::Holder {
            path: spelled(path),
            needle: needle.to_string(),
        }) {
            Response::Holder(answered) => answered,
            otherwise => Err(unanswered(&otherwise)),
        }
    }

    /// The ordered call ledger, as the shims on this machine wrote it.
    pub fn ledger(&self) -> Result<String, String> {
        match self.ask(&Request::Ledger {
            control: spelled(&self.control()),
        }) {
            Response::Ledger(held) => held,
            otherwise => Err(unanswered(&otherwise)),
        }
    }

    /// One question, answered where the machine is.
    fn ask(&self, request: &Request) -> Response {
        self.transport.probe(request)
    }

    /// The environment every command on this machine runs under.
    fn wiring(&self) -> Vec<(String, OsString)> {
        let root = self.root();
        let mut path = OsString::from(&self.places.tools);
        // Behind the shims stands the rest of the machine's PATH. A
        // stub machine has nothing else to offer: every tool it
        // answers for is a shim, and the two system directories are
        // there for the shell and the installer's own coreutils. A
        // real machine's tools are the real ones, and they stand
        // where macOS and the package manager put them, so a shim in
        // record mode has something to hand the call to.
        if self.places.own.is_none() {
            for held in [self.places.brew.join("bin"), self.places.brew.join("sbin")] {
                path.push(":");
                path.push(held);
            }
            path.push(":/usr/local/bin");
        }
        path.push(":/usr/bin:/bin");
        if self.places.own.is_none() {
            path.push(":/usr/sbin:/sbin");
        }
        let mut wiring: Vec<(String, OsString)> = vec![
            ("HOME".to_string(), self.home().into()),
            ("PATH".to_string(), path),
            ("TERM".to_string(), "xterm-256color".into()),
            ("LANG".to_string(), "en_US.UTF-8".into()),
            ("TMPDIR".to_string(), root.join("tmp").into()),
            (
                "NIWA_MANAGED_PREFS".to_string(),
                self.places.managed.clone().into(),
            ),
            (
                "HOMEBREW_PREFIX".to_string(),
                self.places.brew.clone().into(),
            ),
            // A pty makes niwa take the terminal path. NO_COLOR keeps
            // the marks and the layout and drops the escape codes, so
            // a snapshot holds what a person sees.
            ("NO_COLOR".to_string(), "1".into()),
            ("LLVM_PROFILE_FILE".to_string(), self.profile()),
        ];
        // niwa never reads this; the shims do. A shell resolves a bare
        // name to a program and passes that bare name on as argv[0], so
        // a shim a command reaches has no directory of its own to find
        // the control directory beside, and this names it outright.
        wiring.push(("NIWA_DRILL_DIR".to_string(), root.join("drill").into()));
        // The clocks a scenario cannot wait out. drills/contracts/
        // knobs.luau names them and the niwa code that reads them.
        for (name, value) in &self.knobs {
            wiring.push((name.clone(), value.into()));
        }
        wiring
    }

    /// Instrumented builds tell children where to write coverage
    /// profiles through this variable. Without it an instrumented
    /// child drops a `default_*.profraw` in the working directory, so
    /// a stray one is aimed at the machine instead.
    fn profile(&self) -> OsString {
        // A guest is not this computer, and a path from a coverage
        // run here names nothing there. Coverage from a virtual
        // machine is a non-goal, so a real machine writes its
        // profiles into its own corner and nobody reads them.
        if self.places.own.is_none() {
            return self.root().join(PROFILE).into();
        }
        std::env::var_os("LLVM_PROFILE_FILE")
            .unwrap_or_else(|| OsString::from(self.root().join(PROFILE)))
    }
}

impl Transport {
    /// One command, with the whole environment it runs under and
    /// nothing else.
    ///
    /// It runs from the machine's own corner rather than from
    /// wherever the caller stood. A tool that writes a file into the
    /// directory it was started in would otherwise write it into the
    /// guest's home, where a law reads it as a change to the machine.
    ///
    /// The remote form clears the guest's own environment with
    /// `env -i`, because an ssh login shell brings one, and asks for
    /// a pty with `-tt`, because a verb a person watches is judged on
    /// what a terminal showed. It goes over as one quoted line for
    /// the reason `remotely` gives.
    fn spawn(
        &self,
        program: &Path,
        args: &[&str],
        wiring: &[(String, OsString)],
        from: &Path,
    ) -> Command {
        match self {
            Self::Local => {
                let mut spawned = Command::new(program);
                spawned.args(args).env_clear().current_dir(from);
                for (name, value) in wiring {
                    spawned.env(name, value);
                }
                spawned
            }
            Self::Ssh { host, key, .. } => {
                let mut told = format!("cd {} && exec env -i", quoted(&spelled(from)));
                for (name, value) in wiring {
                    told.push(' ');
                    told.push_str(&quoted(&format!("{name}={}", value.to_string_lossy())));
                }
                for word in std::iter::once(spelled(program).as_str()).chain(args.iter().copied()) {
                    told.push(' ');
                    told.push_str(&quoted(word));
                }
                let mut spawned = dial(host, key);
                spawned.arg("-tt").arg("--").arg(told);
                spawned
            }
        }
    }

    /// Put these bytes on the machine, making the directories above
    /// them.
    ///
    /// The far end takes them on the standard input of one `cat`,
    /// because a payload is bytes and ssh's own argv is words. The
    /// remote shell reads what this builds, so every path it carries
    /// is quoted for that shell and for no other.
    fn send(&self, bytes: &[u8], to: &Path) -> Result<(), String> {
        match self {
            Self::Local => {
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                }
                std::fs::write(to, bytes).map_err(|error| error.to_string())
            }
            Self::Ssh { host, key, work } => {
                let mut spawned = dial(host, key);
                spawned.arg("--").arg(remotely(work, &laying(to)));
                // The bytes go through as text: everything a scenario
                // sends is a config, a script or a compiled inventory,
                // and all three are UTF-8.
                let held = String::from_utf8(bytes.to_vec())
                    .map_err(|_| format!("{} is not text, and only text is sent", to.display()))?;
                let transcript = crate::spawn::piped(spawned, Some(&held), REACH)
                    .map_err(|trouble| trouble.happened)?;
                if transcript.code == 0 {
                    return Ok(());
                }
                Err(format!(
                    "{} was not written: the far end exited {} · {}",
                    to.display(),
                    transcript.code,
                    transcript.text.trim()
                ))
            }
        }
    }

    /// One shell command that arranges the machine, run where the
    /// machine is.
    ///
    /// It is the runner's own work and never a scenario's step:
    /// nothing it does is recorded, and nothing it runs is niwa. It
    /// is how a machine at the far end gets the directories, the
    /// binary and the shims that a machine on this computer gets
    /// from `contracts.plant`.
    fn arrange(&self, script: &str) -> Result<(), String> {
        let mut spawned = match self {
            Self::Local => {
                let mut spawned = Command::new("/bin/sh");
                spawned.arg("-c").arg(script);
                spawned
            }
            Self::Ssh { host, key, work } => {
                let mut spawned = dial(host, key);
                spawned.arg("--").arg(remotely(work, script));
                spawned
            }
        };
        spawned.env_clear();
        let transcript =
            crate::spawn::piped(spawned, None, REACH).map_err(|trouble| trouble.happened)?;
        if transcript.code == 0 {
            return Ok(());
        }
        Err(format!(
            "the machine was not arranged: it exited {} · {}",
            transcript.code,
            transcript.text.trim()
        ))
    }

    /// One question about the machine, answered where the machine is.
    ///
    /// The far end runs the same `probe.rs` this process would have
    /// run, as `niwa-drill-shim --probe`: the request goes in as JSON
    /// and the answer comes back as JSON. ssh may say things of its
    /// own on the way, so the answer is the line that reads back as
    /// one rather than the whole of what came out.
    fn probe(&self, request: &Request) -> Response {
        match self {
            Self::Local => crate::probe::answer(request),
            Self::Ssh { host, key, work } => {
                let Ok(asked) = serde_json::to_string(request) else {
                    return Response::Unanswered("the request did not render".to_string());
                };
                let mut spawned = dial(host, key);
                spawned.arg("--").arg(remotely(
                    work,
                    &format!("exec {} --probe", quoted(&spelled(&shim(work)))),
                ));
                match crate::spawn::piped(spawned, Some(&asked), REACH) {
                    Err(trouble) => Response::Unanswered(trouble.happened),
                    Ok(transcript) => transcript
                        .text
                        .lines()
                        .find_map(|line| serde_json::from_str(line).ok())
                        .unwrap_or_else(|| {
                            Response::Unanswered(format!(
                                "the far end exited {} and answered nothing readable · {}",
                                transcript.code,
                                transcript.text.trim()
                            ))
                        }),
                }
            }
        }
    }
}

/// One ssh to a clone, before anything is asked of it.
///
/// A clone carries the image's own disk, so every clone offers the
/// image's host key under an address the last clone had. Holding that
/// key against a `known_hosts` file would refuse the second clone and
/// go on refusing, so the key is not what says which machine this is:
/// the address is, and the key in `-i` is what the machine asks of us.
/// `BatchMode` is what turns a missing key into a failed command
/// instead of a prompt nobody is there to answer.
fn dial(host: &str, key: &Path) -> Command {
    let mut spawned = Command::new("ssh");
    spawned.args(DIALED).arg(key).arg(host);
    spawned
}

/// Every ssh a drill makes, before the work: no prompt, no
/// `known_hosts`, no agent, and then the one key that authenticates
/// the runner.
///
/// `IdentitiesOnly` and `IdentityAgent` are what keep the person's own
/// keys out of it. Without them ssh offers every identity the agent
/// holds before it reaches the one named here, and a guest that
/// refuses six of them closes the connection before the seventh.
///
/// The boundary this draws: `StrictHostKeyChecking=no` and a null
/// `known_hosts` mean the connection is not proof against a machine in
/// the middle. It is a connection on the private network tart put the
/// guest on, to a clone this run made and will delete, and no drill
/// signs in with a real Apple ID or carries a real secret over it, so
/// there is nothing on the wire a machine in the middle could take. A
/// drill that reached a real remote would not use this.
pub const DIALED: [&str; 15] = [
    "-o",
    "BatchMode=yes",
    // A first connection to an address is a new host key every time,
    // because every clone carries the image's. ssh says so on its
    // error stream, and that line would land in the middle of what a
    // guest answered.
    "-o",
    "LogLevel=ERROR",
    "-o",
    "StrictHostKeyChecking=no",
    "-o",
    "UserKnownHostsFile=/dev/null",
    "-o",
    "IdentitiesOnly=yes",
    "-o",
    "IdentityAgent=none",
    "-o",
    "PreferredAuthentications=publickey",
    "-i",
];

/// Where the runner keeps its own corner of a real machine.
///
/// It is outside the home because a law walks the home: the ledger,
/// the payload and the shims are the observer's, and a machine that
/// held them among its own files would report the runner as a change
/// to itself.
pub const WORK: &str = "/private/tmp/niwa-drill";

/// The corner's own name, which is the leaf of `WORK`. A slot stands
/// under `$RUNNER_TEMP` instead of under the guest's temporary
/// directory, because that is the directory the job's own cleanup
/// takes away.
const CORNER: &str = "niwa-drill";

/// Where a slot's homes stand under the account the job runs as. Each
/// case gets one of its own, so a case never reads the home the case
/// before it lived in.
const CASES: &str = "drill";

/// The package prefix a real Mac has.
const BREW: &str = "/opt/homebrew";

/// The managed preferences a real Mac has.
const MANAGED: &str = "/Library/Preferences";

/// How far into the package prefix a mark reads: the formulae and the
/// casks that stand there, and not the tens of thousands of files
/// inside each one.
const BREW_DEPTH: usize = 2;

/// How far into the managed preferences a mark reads. A domain is one
/// file, and `ByHost` holds another level of them.
const MANAGED_DEPTH: usize = 2;

/// The files a declaration edits whose directories are the system's.
/// A root that walked `/etc` would read the system changing and call
/// it niwa.
const NAMED: [&str; 2] = ["/etc/hosts", "/etc/shells"];

/// The shell that builds a real machine: the directories, the binary
/// where a real install puts it, and one symlink to the shim per tool
/// the contracts cover.
///
/// The payload share is read-only, so everything a scenario runs is
/// copied off it onto the guest's own disk. A run off the share would
/// be measuring a filesystem the real world does not have.
fn planting<'a>(
    places: &Places,
    shim: &Path,
    share: &Path,
    tools: impl Iterator<Item = &'a str>,
) -> String {
    use std::fmt::Write as _;
    let root = quoted(&places.root.display().to_string());
    let bin = quoted(&places.tools.display().to_string());
    let shim = quoted(&shim.display().to_string());
    let niwa = quoted(&places.niwa.display().to_string());
    let mut script = format!(
        "set -e\n\
         rm -rf {root}\n\
         mkdir -p {bin} {root}/tmp {root}/drill {root}/payload {}\n\
         cp {}/niwa {niwa}\n\
         cp {}/niwa-drill-shim {shim}\n\
         chmod 755 {niwa} {shim}\n",
        quoted(&places.bin.display().to_string()),
        quoted(&share.display().to_string()),
        quoted(&share.display().to_string()),
    );
    for tool in tools {
        // The tool name is quoted with the rest of its path: a contract
        // file names its own tool, and a name carrying a shell character
        // would otherwise reach the shell that plants the machine.
        let _ = writeln!(
            script,
            "ln -sf {shim} {}",
            quoted(&places.tools.join(tool).display().to_string())
        );
    }
    script
}

/// One shell script, as ssh has to be handed it.
///
/// ssh joins everything after the host with spaces and gives the
/// result to the guest's login shell as one line, so a script goes
/// over as one argument and every path inside it is quoted for that
/// shell. It starts in the machine's own corner and names where an
/// instrumented build writes its profile, because a tool that wrote
/// where it was started would write into the home a law reads.
pub fn remotely(work: &Path, script: &str) -> String {
    format!(
        "cd {} && LLVM_PROFILE_FILE={} {script}",
        quoted(&spelled(work)),
        quoted(&spelled(&work.join(PROFILE)))
    )
}

/// The shim, standing in the machine's own corner of the guest's
/// disk. A machine at the far end answers about itself by running it.
fn shim(work: &Path) -> PathBuf {
    work.join("niwa-drill-shim")
}

/// Where an instrumented build writes its coverage profiles.
///
/// Every command the runner runs on a machine names it, because a
/// build that was not told writes a file into the directory it was
/// started in, and on a real machine a law would read that file as a
/// change to the machine.
const PROFILE: &str = "%p-%m.profraw";

/// The command that lays one file at the far end, with the
/// directories above it.
fn laying(to: &Path) -> String {
    let path = quoted(&to.display().to_string());
    let above = to
        .parent()
        .map(|parent| format!("mkdir -p {} && ", quoted(&parent.display().to_string())))
        .unwrap_or_default();
    format!("{above}cat >{path}")
}

/// One word, as a shell reads it back whole.
///
/// Single quotes take every character literally, and the one
/// character they cannot carry is the quote itself: it closes the
/// string, is escaped outside it, and the next one opens the rest.
pub fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// Why a real-world run stops before it starts.
///
/// The rule is the machine, not the intent: a scenario may only run
/// where it can throw the machine away afterwards. Two things attest
/// that, and both are somebody else's promise to delete the machine: a
/// clone this run made, and a runner GitHub takes away with the job.
fn undisposable(world: World, disposal: &Disposal) -> Option<String> {
    match (world, disposal) {
        (World::Real, Disposal::None) => Some(
            "the world is real and nothing attests this machine can be thrown away".to_string(),
        ),
        _ => None,
    }
}

/// A path as a request spells it. Nothing on a machine is named
/// outside UTF-8, which the mark walk holds every machine to.
fn spelled(path: &Path) -> String {
    path.display().to_string()
}

/// What the transport said when it could not put the question at all.
fn unanswered(response: &Response) -> String {
    match response {
        Response::Unanswered(happened) => happened.clone(),
        _ => "the machine answered a different question".to_string(),
    }
}

/// The binary the scenarios drive, put on the machine's own PATH.
///
/// `niwa uninstall` removes the file `current_exe()` names, and the
/// developer's build is not a drill's to delete. A hard link costs
/// nothing and shares one inode, so it is what every machine gets. A
/// binary on another filesystem cannot be linked to, and that machine
/// gets a copy: no scenario ever runs the binary where the developer
/// built it.
fn stand_in(bin: &Path, niwa: &Path) -> Result<(), String> {
    let stood = bin.join("niwa");
    if std::fs::hard_link(niwa, &stood).is_ok() {
        return Ok(());
    }
    std::fs::copy(niwa, &stood)
        .map_err(|error| format!("the binary was not put on the machine: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn far() -> Transport {
        Transport::Ssh {
            host: "admin@192.168.64.5".to_string(),
            key: PathBuf::from("/keys/drills"),
            work: PathBuf::from("/private/tmp/niwa-drill/drill-x-1"),
        }
    }

    fn argv(spawned: &Command) -> Vec<String> {
        spawned
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    /// The far end, as the drills will reach it: a key, no prompt, a
    /// pty, and the machine's own environment in place of the guest's.
    #[test]
    fn a_remote_command_carries_the_wiring_ssh_would_otherwise_drop() {
        let wiring = [("HOME".to_string(), OsString::from("/Users/admin"))];
        let spawned = far().spawn(
            Path::new("niwa"),
            &["plan", "--json"],
            &wiring,
            Path::new("/private/tmp/niwa-drill/drill-x-1"),
        );
        assert_eq!(spawned.get_program(), "ssh");
        let mut wanted: Vec<String> = DIALED.iter().map(ToString::to_string).collect();
        wanted.extend(
            [
                "/keys/drills",
                "admin@192.168.64.5",
                "-tt",
                "--",
                concat!(
                    "cd '/private/tmp/niwa-drill/drill-x-1' && exec env -i ",
                    "'HOME=/Users/admin' 'niwa' 'plan' '--json'"
                ),
            ]
            .map(ToString::to_string),
        );
        assert_eq!(argv(&spawned), wanted);
    }

    /// A tool that writes a file into the directory it was started in
    /// would write it into the guest's home, where a law reads it as a
    /// change to the machine. Both hosts start a command in the
    /// machine's own corner instead.
    #[test]
    fn a_command_starts_in_the_machines_own_corner() {
        let wiring = [("HOME".to_string(), OsString::from("/tmp/drill-x/home"))];
        let spawned = Transport::Local.spawn(
            Path::new("/bin/sh"),
            &["-c", "true"],
            &wiring,
            Path::new("/tmp/drill-x"),
        );
        assert_eq!(spawned.get_current_dir(), Some(Path::new("/tmp/drill-x")));
    }

    /// A payload crosses as bytes on one `cat`, under the directories
    /// it needs, and the path reaches the remote shell quoted.
    #[test]
    fn a_file_sent_to_the_far_end_is_one_shell_command() {
        assert_eq!(
            laying(Path::new("/Users/admin/.config/niwa/init.luau")),
            "mkdir -p '/Users/admin/.config/niwa' && cat >'/Users/admin/.config/niwa/init.luau'"
        );
    }

    /// A path a shell would read as two words, or as a command of its
    /// own, is one word again on the other side.
    #[test]
    fn a_path_a_shell_would_read_is_quoted_whole() {
        assert_eq!(quoted("/Users/admin/a b"), "'/Users/admin/a b'");
        assert_eq!(quoted("$(rm -rf /)"), "'$(rm -rf /)'");
        assert_eq!(quoted("it's"), "'it'\\''s'");
    }

    /// ssh joins everything after the host into one line for the
    /// guest's login shell, so a script has to arrive as one word or
    /// `sh -c` reads only the first of it.
    #[test]
    fn a_script_reaches_the_far_end_as_one_word() {
        assert_eq!(
            remotely(Path::new("/private/tmp/w"), "mkdir -p /a && cat >/a/b"),
            concat!(
                "cd '/private/tmp/w' && ",
                "LLVM_PROFILE_FILE='/private/tmp/w/%p-%m.profraw' ",
                "mkdir -p /a && cat >/a/b"
            )
        );
    }

    /// The two hosts build one machine.
    ///
    /// A machine on this computer is built with the filesystem, and a
    /// machine at the far end is built by a shell script. Two ways of
    /// building one thing is two things that can drift, so the script
    /// is run here and what it leaves is held against the one list
    /// both of them read.
    #[test]
    fn both_hosts_build_the_same_machine() {
        let repo = Path::new(crate::REPO);
        let share = tempfile::tempdir().unwrap();
        for name in ["niwa", "niwa-drill-shim"] {
            std::fs::write(share.path().join(name), "a binary").unwrap();
        }
        let contracts = Contracts::load(
            &repo.join("drills/contracts"),
            share.path().join("niwa-drill-shim"),
        )
        .unwrap();

        let here = tempfile::tempdir().unwrap();
        let places = far_places(here.path(), &here.path().join("home"));
        let shim = places.root.join("niwa-drill-shim");
        Transport::Local
            .arrange(&planting(&places, &shim, share.path(), contracts.linked()))
            .unwrap();

        let mut linked: Vec<String> = std::fs::read_dir(&places.tools)
            .unwrap()
            .map(|found| found.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        linked.sort();
        let mut wanted: Vec<String> = contracts.linked().map(ToString::to_string).collect();
        wanted.sort();
        assert_eq!(linked, wanted);
        for tool in &wanted {
            assert_eq!(
                std::fs::read_link(places.tools.join(tool)).unwrap(),
                shim,
                "{tool} does not point at the shim"
            );
        }
        for made in [places.root.join("tmp"), places.root.join("drill")] {
            assert!(made.is_dir(), "{} was not made", made.display());
        }
        assert!(places.niwa.is_file());
        assert!(shim.is_file());
    }

    /// A machine at the far end, as `Machine::new` lays one out.
    fn far_places(root: &Path, home: &Path) -> Places {
        Places {
            own: None,
            root: root.to_path_buf(),
            home: home.to_path_buf(),
            bin: home.join(".local/bin"),
            brew: PathBuf::from(BREW),
            managed: PathBuf::from(MANAGED),
            tools: root.join("bin"),
            niwa: home.join(".local/bin/niwa"),
        }
    }

    /// The release bin stands inside the home on a real machine, so
    /// the home hands that subtree over: a file the installer laid
    /// there is `[bin]/niwa` and nothing else. On a stub machine the
    /// two places are siblings and nothing is handed over.
    #[test]
    fn the_home_hands_the_release_bin_to_the_root_that_walks_it() {
        let handed: Vec<Vec<String>> = far_machine()
            .roots()
            .into_iter()
            .map(|root| root.apart)
            .collect();
        assert_eq!(handed[0], ["/Users/admin/.local/bin"]);
        assert!(handed[1..].iter().all(Vec::is_empty), "{handed:?}");
        let here = stub_machine("the-two-places-a-stub-keeps-apart");
        assert!(here.roots().iter().all(|root| root.apart.is_empty()));
    }

    /// The places a real machine's mark walks, and how deep each one
    /// goes. The package prefix and the managed preferences are read
    /// at a depth because the whole of either is a hundred thousand
    /// files; the two named files are read on their own because the
    /// directory around each is the system's.
    #[test]
    fn a_real_machine_walks_the_places_macos_gives_it() {
        let machine = Machine {
            places: far_places(
                Path::new("/private/tmp/niwa-drill/drill-x-1"),
                Path::new("/Users/admin"),
            ),
            transport: Transport::Local,
            disposal: Disposal::None,
            knobs: Vec::new(),
            churn: None,
            release: None,
        };
        let walked: Vec<(String, String, Option<usize>)> = machine
            .roots()
            .into_iter()
            .map(|root| (root.shown, root.place, root.depth))
            .collect();
        assert_eq!(
            walked,
            [
                ("~".to_string(), "/Users/admin".to_string(), None),
                (
                    "[bin]".to_string(),
                    "/Users/admin/.local/bin".to_string(),
                    None
                ),
                ("[brew]".to_string(), "/opt/homebrew".to_string(), Some(2)),
                (
                    "[managed]".to_string(),
                    "/Library/Preferences".to_string(),
                    Some(2)
                ),
                ("/etc/hosts".to_string(), "/etc/hosts".to_string(), None),
                ("/etc/shells".to_string(), "/etc/shells".to_string(), None),
            ]
        );
    }

    /// One case's slot, as the batch tier hands one over.
    fn slot(case: &str) -> Slot {
        Slot {
            case: case.to_string(),
            temp: PathBuf::from("/Users/runner/work/_temp"),
            under: PathBuf::from(crate::hosted::HOME),
            by: "the hosted runner this job ran on".to_string(),
            churn: Churn {
                file: "runner-macos15".to_string(),
                paths: Vec::new(),
            },
            release: None,
        }
    }

    /// A case on a runner gets a home under the account the job runs
    /// as and a corner under the directory the job's own cleanup takes
    /// away. Two cases of one slot share neither.
    #[test]
    fn each_case_of_a_slot_gets_a_home_and_a_corner_of_its_own() {
        let first = slot("four-answers-0");
        let second = slot("four-answers-1");
        assert_eq!(
            first.home(),
            Path::new("/Users/runner/drill/four-answers-0/home")
        );
        assert_eq!(
            first.root(),
            Path::new("/Users/runner/work/_temp/niwa-drill/four-answers-0")
        );
        assert_ne!(first.home(), second.home());
        assert_ne!(first.root(), second.root());
    }

    /// A slot's machine is read exactly as a guest is: the same
    /// places, at the same depths. A law that read a runner through
    /// different roots would be judging a different machine.
    #[test]
    fn a_slot_is_walked_the_way_a_guest_is() {
        let held = slot("four-answers-0");
        let machine = Machine {
            places: far_places(&held.root(), &held.home()),
            transport: Transport::Local,
            disposal: Disposal::Marked { by: held.by },
            knobs: Vec::new(),
            churn: None,
            release: None,
        };
        let walked: Vec<(String, Option<usize>)> = machine
            .roots()
            .into_iter()
            .map(|root| (root.shown, root.depth))
            .collect();
        assert_eq!(
            walked,
            [
                ("~".to_string(), None),
                ("[bin]".to_string(), None),
                ("[brew]".to_string(), Some(BREW_DEPTH)),
                ("[managed]".to_string(), Some(MANAGED_DEPTH)),
                ("/etc/hosts".to_string(), None),
                ("/etc/shells".to_string(), None),
            ]
        );
        // A runner is measured as it runs, like every other real
        // machine.
        assert_eq!(machine.deadlines().run, REAL.run);
    }

    /// The runner goes when the job does, so a report says where the
    /// artifacts are rather than a command that would reach nothing.
    #[test]
    fn a_marked_machine_is_kept_by_naming_what_answers_for_it() {
        let held = slot("four-answers-0");
        let machine = Machine {
            places: far_places(&held.root(), &held.home()),
            transport: Transport::Local,
            disposal: Disposal::Marked { by: held.by },
            knobs: Vec::new(),
            churn: None,
            release: None,
        };
        assert_eq!(machine.keep(), "the hosted runner this job ran on");
    }

    /// One machine at the far end, as `Machine::new` builds one, with
    /// nothing behind the transport.
    fn far_machine() -> Machine {
        Machine {
            places: far_places(
                Path::new("/private/tmp/niwa-drill/drill-x-1"),
                Path::new("/Users/admin"),
            ),
            transport: Transport::Local,
            disposal: Disposal::None,
            knobs: Vec::new(),
            churn: None,
            release: None,
        }
    }

    fn wired(machine: &Machine) -> String {
        machine
            .wiring()
            .into_iter()
            .find(|(name, _)| name == "PATH")
            .map(|(_, path)| path.to_string_lossy().into_owned())
            .expect("every machine wires a PATH")
    }

    /// A real machine's tools are the real ones, so behind the shims
    /// stands the PATH macOS and the package manager gave the guest.
    /// A shim in record mode hands the call to what it finds there.
    #[test]
    fn a_real_machine_reaches_the_tools_its_operating_system_holds() {
        assert_eq!(
            wired(&far_machine()),
            "/private/tmp/niwa-drill/drill-x-1/bin:/opt/homebrew/bin:/opt/homebrew/sbin:\
             /usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        );
    }

    /// A stub machine answers for every tool it inventories, and the
    /// two system directories behind its shims are the shell's own.
    #[test]
    fn a_stub_machine_reaches_its_shims_and_the_shell() {
        let machine = stub_machine("the-path-a-stub-has");
        let path = wired(&machine);
        assert_eq!(
            path,
            format!("{}:/usr/bin:/bin", machine.places.tools.display())
        );
    }

    /// The shims on a real machine are told to write the call down
    /// and hand it to the tool that is really there.
    #[test]
    fn a_real_machines_shims_are_put_in_record_mode() {
        let rendered = far_machine().recording().unwrap();
        let held: crate::inventory::Record = serde_json::from_str(&rendered).unwrap();
        assert_eq!(held.niwa, "/Users/admin/.local/bin/niwa");
        assert_eq!(
            held.shim,
            "/private/tmp/niwa-drill/drill-x-1/niwa-drill-shim"
        );
    }

    /// A stub machine takes the compiled contracts instead: its shims
    /// answer from them, and a record would put the machine's own
    /// tools in front of niwa.
    #[test]
    fn a_stub_machine_takes_the_contracts_and_no_record() {
        let machine = stub_machine("the-inventory-a-stub-takes");
        assert!(machine.control().join("inventory.json").is_file());
        assert!(!machine.control().join("record.json").exists());
    }

    /// One machine on this computer, built the way a scenario's own
    /// is.
    fn stub_machine(id: &str) -> Machine {
        let repo = Path::new(crate::REPO);
        let contracts =
            Contracts::load(&repo.join("drills/contracts"), crate::REPO.into()).unwrap();
        Machine::new(
            id,
            &contracts,
            Vec::new(),
            &repo.join("target/debug/niwa"),
            &[],
            World::Stub,
            Standing::Own,
        )
        .unwrap()
    }

    /// A real machine is measured as it runs. A verb told to hurry is
    /// a verb nobody watched.
    #[test]
    fn the_two_worlds_carry_their_own_deadlines() {
        assert!(REAL.run > STUB.run);
        assert!(REAL.hand > STUB.hand);
        assert!(REAL.install > STUB.install);
        assert!(REAL.injected > STUB.injected);
    }

    /// Without this, ssh offers every identity the person's agent
    /// holds before it reaches the one the drills made, and a guest
    /// that refused six of them closes the connection before the
    /// seventh.
    #[test]
    fn a_drill_connection_offers_one_key_and_no_others() {
        let dialed = DIALED.join(" ");
        assert!(dialed.contains("IdentitiesOnly=yes"), "{dialed}");
        assert!(dialed.contains("IdentityAgent=none"), "{dialed}");
    }

    /// A machine at the far end answers about itself by running the
    /// shim that stands on its own disk.
    #[test]
    fn a_remote_probe_runs_the_shim_on_the_guests_own_disk() {
        let Transport::Ssh { host, key, work } = far() else {
            panic!("the transport is the far end");
        };
        let mut spawned = dial(&host, &key);
        spawned.arg("--").arg(remotely(
            &work,
            &format!("exec {} --probe", quoted(&spelled(&shim(&work)))),
        ));
        let told = argv(&spawned).pop().unwrap();
        assert!(
            told.contains("cd '/private/tmp/niwa-drill/drill-x-1'"),
            "{told}"
        );
        assert!(told.contains("LLVM_PROFILE_FILE="), "{told}");
        assert!(
            told.ends_with("exec '/private/tmp/niwa-drill/drill-x-1/niwa-drill-shim' --probe"),
            "{told}"
        );
    }

    /// A local command is the program itself, under that environment
    /// and no other.
    #[test]
    fn a_local_command_runs_the_program_with_the_environment_cleared() {
        let wiring = [("HOME".to_string(), OsString::from("/tmp/drill-x/home"))];
        let spawned = Transport::Local.spawn(
            Path::new("/bin/sh"),
            &["-c", "true"],
            &wiring,
            Path::new("/tmp/drill-x"),
        );
        assert_eq!(spawned.get_program(), "/bin/sh");
        let argv: Vec<String> = spawned
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(argv, ["-c", "true"]);
    }

    /// The stub tier is a temporary directory on the developer's own
    /// computer, and a real-world run is refused for that reason and
    /// not for the tier it asked for.
    #[test]
    fn a_machine_nothing_attests_for_is_refused_a_real_world() {
        assert!(undisposable(World::Stub, &Disposal::None).is_none());
        assert!(
            undisposable(
                World::Real,
                &Disposal::Cloned {
                    reached: "tart run drill-four-answers-7".to_string()
                }
            )
            .is_none()
        );
        let refused = undisposable(World::Real, &Disposal::None).unwrap();
        assert!(refused.contains("thrown away"), "{refused}");
    }
}
