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
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use clap::ValueEnum;
use tempfile::TempDir;

use crate::contract::Contracts;
use crate::inventory::{Behaving, HAND, KILL, TAKEN, WOUND_READY, WOUND_RELEASED};
use crate::probe::{Held, Mark, Request, Response, Root, Stat};
use crate::transport::{PROFILE, Transport, quoted, shim, spelled};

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
    /// A stub machine stands in a directory on this computer, on the
    /// ground its scenario's machines share, and every place of its
    /// own is under its root.
    stub: bool,
    /// The runner's own corner: the control directory, the payload,
    /// the shims and the temporary directory sit under this.
    root: PathBuf,
    /// Where a hand step lays a repository a forwarded git reaches as
    /// upstream. It stands outside every root a mark walks: an
    /// upstream is the world's, not the machine's.
    remotes: PathBuf,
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
    /// A directory on this computer, on the ground its scenario's
    /// machines share. Nothing attests it, so the real world refuses
    /// it before anything is built.
    Own(Plot),
    Guest(Guest),
    Slot(Slot),
}

/// The temporary directory one stub scenario's machines stand in.
///
/// Each machine has a root of its own here, and the remotes directory
/// stands beside them. The remotes are the one place two machines of a
/// scenario both reach, which is what a repository both of them push
/// to and pull from needs. Its owner keeps it when a scenario fails.
pub struct Ground {
    held: TempDir,
}

impl Ground {
    pub fn new(id: &str) -> Result<Self, String> {
        tempfile::Builder::new()
            .prefix(&format!("drill-{id}-"))
            .tempdir()
            .map(|held| Self { held })
            .map_err(|error| format!("the machine was not built: {error}"))
    }

    /// The place of one machine on this ground.
    ///
    /// `place` is the machine's position among the names its scenario
    /// declares. A scenario that declares none has one machine, at
    /// position zero, with no name. That machine answers `drillhost`
    /// and the hardware id ending in D411, the values every snapshot
    /// and stamp fixture holds. Each later machine's id counts up from
    /// that one, so two machines of one scenario never share an id.
    pub fn plot(&self, name: Option<&str>, place: usize) -> Plot {
        Plot {
            root: self.held.path().join(name.unwrap_or(UNNAMED)),
            remotes: self.held.path().join(REMOTES),
            identity: Identity {
                host: name.unwrap_or(HOST).to_string(),
                hardware: format!("00000000-0000-0000-0000-{:012X}", HARDWARE + place),
            },
        }
    }

    /// Leave the ground standing after the scenario is done with it,
    /// and say where it stands.
    pub fn keep(self) -> String {
        self.held.keep().display().to_string()
    }
}

/// One stub machine's place on its scenario's ground.
pub struct Plot {
    root: PathBuf,
    remotes: PathBuf,
    identity: Identity,
}

/// What tells one stub machine from another on the same ground: the
/// name `scutil` and `uname -n` answer with, and the hardware id
/// `ioreg` answers with. niwa names a stamp after the first and keys
/// it on the second.
struct Identity {
    host: String,
    hardware: String,
}

/// The root of a machine its scenario gave no name.
const UNNAMED: &str = "machine";

/// perl's own words for a new session, then the command it was handed.
/// A session that will not drop, or a command that will not start,
/// exits `DETACH_FAILED`.
const DETACHED: &str = "use POSIX; unless (POSIX::setsid() > 0) { print STDERR \"setsid: $!\\n\"; exit 125 } exec @ARGV; print STDERR \"exec: $!\\n\"; exit 125";

/// The exit of a detach that failed before the installer started.
/// `install.sh` exits 1 for every refusal of its own, and perl's `die`
/// exits with the error number, which for a refused `setsid` is 1 as
/// well. 125 is the code a wrapper takes for its own failure, as `env`
/// and `nice` do, and none of the tools the installer runs uses it.
pub const DETACH_FAILED: i32 = 125;

/// The host name a stub machine with no name of its own answers with.
const HOST: &str = "drillhost";

/// The last word of the hardware id the first stub machine of a
/// scenario answers with. Its digits spell no real Mac's.
const HARDWARE: usize = 0xD411;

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
pub struct Split {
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
    /// What tells a stub machine from the others on its ground. A real
    /// machine's own tools answer for it, so it has none.
    identity: Option<Identity>,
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

/// Why a machine was not built, and what to do about it when running
/// the scenario again is not the whole answer.
#[derive(Debug)]
pub struct Unbuilt {
    pub happened: String,
    pub next: Option<String>,
}

impl From<String> for Unbuilt {
    fn from(happened: String) -> Self {
        Self {
            happened,
            next: None,
        }
    }
}

/// A caller that reports in one line keeps the next step in it.
impl From<Unbuilt> for String {
    fn from(unbuilt: Unbuilt) -> Self {
        match unbuilt.next {
            Some(next) => format!("{}; {next}", unbuilt.happened),
            None => unbuilt.happened,
        }
    }
}

/// Everything one standing decides, read in a single pass over it: the
/// machine's places, the transport that reaches it, what attests it can
/// be thrown away, what its operating system moves on its own, the
/// release it fetches, and the read-only share a payload arrives
/// through.
struct Layout {
    places: Places,
    transport: Transport,
    disposal: Disposal,
    identity: Option<Identity>,
    churn: Option<Churn>,
    release: Option<crate::release::Release>,
    share: Option<PathBuf>,
}

/// Read the standing once into everything the machine is built from.
///
/// A stub machine stands on a ground its scenario made; a slot and a
/// guest are corners of machines somebody else booted, so this only
/// names their places. The real world is refused here, before anything
/// is made, and `Own` is the only standing it can be refused on: the
/// other two carry an attestation by construction.
fn lay_out(world: World, standing: Standing) -> Result<Layout, String> {
    Ok(match standing {
        Standing::Own(plot) => {
            let disposal = Disposal::None;
            if let Some(refusal) = undisposable(world, &disposal) {
                return Err(refusal);
            }
            let root = plot.root;
            let places = Places {
                stub: true,
                home: root.join("home"),
                bin: root.join("bin"),
                brew: root.join("brew"),
                managed: root.join("managed"),
                tools: root.join("bin"),
                niwa: root.join("bin/niwa"),
                remotes: plot.remotes,
                root,
            };
            Layout {
                places,
                transport: Transport::Local,
                disposal,
                identity: Some(plot.identity),
                churn: None,
                release: None,
                share: None,
            }
        }
        // A case's corner goes under the directory the job's own
        // cleanup takes away, and its home goes under the account the
        // job runs as: a home inside the corner would be a home no verb
        // could reach the way a person's is.
        Standing::Slot(slot) => {
            let disposal = Disposal::Marked {
                by: slot.by.clone(),
            };
            let churn = Some(slot.churn.clone());
            let release = slot.release.clone();
            let root = slot.root();
            let home = slot.home();
            let places = Places {
                stub: false,
                bin: home.join(".local/bin"),
                brew: PathBuf::from(BREW),
                managed: PathBuf::from(MANAGED),
                tools: root.join("bin"),
                niwa: home.join(".local/bin/niwa"),
                remotes: root.join(REMOTES),
                home,
                root,
            };
            Layout {
                places,
                transport: Transport::Local,
                disposal,
                identity: None,
                churn,
                release,
                share: None,
            }
        }
        Standing::Guest(guest) => {
            let disposal = Disposal::Cloned {
                reached: format!(
                    "tart run {}, then ssh -i {} {}",
                    guest.vm,
                    guest.key.display(),
                    guest.host
                ),
            };
            let churn = Some(guest.churn.clone());
            let release = guest.release.clone();
            let share = Some(guest.payload.clone());
            // The runner's corner is outside the home on purpose: a law
            // walks the home, and the ledger and the payload are the
            // observer's rather than the machine's.
            let root = PathBuf::from(WORK).join(&guest.vm);
            let places = Places {
                stub: false,
                home: guest.home.clone(),
                bin: guest.home.join(".local/bin"),
                brew: PathBuf::from(BREW),
                managed: PathBuf::from(MANAGED),
                tools: root.join("bin"),
                // A real machine runs the binary where a real install
                // puts it, so `niwa uninstall` removes the file a
                // person's own would.
                niwa: guest.home.join(".local/bin/niwa"),
                remotes: root.join(REMOTES),
                root,
            };
            let transport = Transport::Ssh {
                host: guest.host,
                key: guest.key,
                work: places.root.clone(),
            };
            Layout {
                places,
                transport,
                disposal,
                identity: None,
                churn,
                release,
                share,
            }
        }
    })
}

impl Machine {
    /// A home, a bin holding the tools the contracts cover, and the
    /// directories niwa's environment variables point at.
    ///
    /// A guest is a machine somebody else booted and will delete, and
    /// a slot is one case's corner of a machine GitHub throws away.
    /// Standing on neither, this is a directory on its scenario's
    /// ground on this computer, which the real world refuses before it
    /// builds anything.
    pub fn new(
        contracts: &Contracts,
        behaviors: Vec<Behaving>,
        niwa: &Path,
        knobs: &[(String, String)],
        world: World,
        standing: Standing,
    ) -> Result<Self, Unbuilt> {
        let unbuilt = |error: std::io::Error| format!("the machine was not built: {error}");
        let Layout {
            places,
            transport,
            disposal,
            identity,
            churn,
            release,
            share,
        } = lay_out(world, standing)?;
        let machine = Self {
            places,
            transport,
            disposal,
            identity,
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
                    machine.places.remotes.clone(),
                    machine.places.managed.clone(),
                ] {
                    std::fs::create_dir_all(&directory).map_err(unbuilt)?;
                }
                // The tools lead to the machine's own shim and not to the
                // build's. A rebuild or a `cargo clean` replaces or removes
                // the build's file, and a link that led there would then
                // lead nowhere for the rest of the run, so each tool would
                // resolve past the machine's bin to the real one.
                let own = shim(&machine.places.root);
                stand_in(contracts.shim(), &own)
                    .and_then(|()| contracts.plant(&machine.places.root, &own))
                    .map_err(|happened| Unbuilt {
                        happened,
                        next: Some(
                            "build the shim with cargo build, or point NIWA_BIN at a directory that holds it"
                                .to_string(),
                        ),
                    })?;
                stand_in(niwa, &machine.places.bin.join("niwa"))?;
            }
            (Transport::Ssh { work, .. }, Some(share)) => {
                let script = planting(
                    &machine.places,
                    &shim(work),
                    &share,
                    contracts.inventoried(),
                );
                machine.transport.arrange(&script)?;
            }
            (Transport::Ssh { .. }, None) => {
                return Err("the machine is at the far end and named no payload"
                    .to_string()
                    .into());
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
        if self.places.stub {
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
        if self.places.stub { &STUB } else { &REAL }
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

    /// Say where a person finds the machine a failure leaves standing.
    /// A failure is worth reading in the state that produced it, so
    /// nothing is swept away first.
    ///
    /// Nothing is kept here. A stub machine's ground is kept by the
    /// scenario that made it, because every machine of the scenario
    /// stands on it. A clone is not deleted here either: the run's own
    /// teardown decides which failure keeps its guest, because only the
    /// run knows which failure was the first.
    pub fn keep(self) -> String {
        match self.disposal {
            Disposal::Cloned { reached } | Disposal::Marked { by: reached } => reached,
            Disposal::None => self.places.root.display().to_string(),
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
    ///
    /// The shell leads a process group of its own, so a kill at the
    /// step's deadline reaches every process the command started in
    /// that group, and not the shell alone. A child that outlived the
    /// shell would hold the step's pipes, and the step would wait on
    /// them past any deadline.
    pub fn shell(&self, command: &str) -> Command {
        let mut shell = self.transport.spawn(
            Path::new("/bin/sh"),
            &["-c", command],
            &self.wiring(),
            self.root(),
        );
        shell.process_group(0);
        shell
    }

    /// One script the machine runs as work of its own, under `knobs`
    /// on top of the environment every command here gets.
    ///
    /// It carries no hand mark. The installer is not niwa and it is
    /// not the scenario's own hand either: what it asks the machine
    /// for is niwa's day one, and the contracts answer for it the way
    /// they answer for a verb.
    ///
    /// `headless` starts the script in a session of its own, which
    /// has no controlling terminal, so `/dev/tty` does not open. A
    /// child of this computer otherwise keeps the terminal the runner
    /// was started from, and a script would take one path at a desk
    /// and another in CI. std's `setsid` is unstable on the pinned
    /// toolchain, and `pre_exec` is unsafe, so perl's `setsid` does
    /// it; a session that will not drop is an exit, never a quiet run
    /// with a terminal. A machine at the far end runs every command on
    /// the terminal ssh gives it, so this is a local machine's.
    pub fn script(
        &self,
        script: &Path,
        args: &[String],
        knobs: &[(String, String)],
        headless: bool,
    ) -> Command {
        let mut wiring = self.wiring();
        for (name, value) in knobs {
            wiring.push((name.clone(), value.into()));
        }
        let named = script.display().to_string();
        let mut told: Vec<&str> = Vec::new();
        let program = if headless && matches!(self.transport, Transport::Local) {
            told.extend(["-e", DETACHED, "/bin/sh"]);
            Path::new("/usr/bin/perl")
        } else {
            Path::new("/bin/sh")
        };
        told.push(&named);
        told.extend(args.iter().map(String::as_str));
        self.transport.spawn(program, &told, &wiring, self.root())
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
    pub fn mark(&self) -> Result<Split, String> {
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
            Split { held, churn }
        })
    }

    /// Everything under the root that a mark leaves to no law: the
    /// control directory with the ledger in it, the machine's own shim,
    /// the payload and the temporary directory. It is read the way a
    /// mark reads, path by path with bits and a digest, and spelled
    /// `[root]/…`.
    ///
    /// No law reads it. It is how a scenario with two machines holds a
    /// step on one to leaving the other alone, the ledger included.
    pub fn corner(&self) -> Result<Mark, String> {
        let root = Root {
            place: spelled(self.root()),
            shown: "[root]".to_string(),
            depth: None,
            apart: self.roots().into_iter().map(|root| root.place).collect(),
        };
        match self.ask(&Request::Mark { roots: vec![root] }) {
            Response::Mark(answered) => answered,
            otherwise => Err(unanswered(&otherwise)),
        }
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

    /// Every file under one directory on the machine, by its full path.
    /// A directory that is not there holds none. A link under it is the
    /// error: the walk records a link and never follows it, so what it
    /// points at is nothing this answer read.
    pub fn files(&self, dir: &Path) -> Result<Vec<PathBuf>, String> {
        let place = spelled(dir);
        let root = Root {
            place: place.clone(),
            shown: place,
            depth: None,
            apart: Vec::new(),
        };
        let held = match self.ask(&Request::Mark { roots: vec![root] }) {
            Response::Mark(answered) => answered?,
            otherwise => return Err(unanswered(&otherwise)),
        };
        let mut files = Vec::new();
        for (path, entry) in held {
            match entry.held {
                Held::File { .. } => files.push(PathBuf::from(path)),
                Held::Link { .. } => {
                    return Err(format!("{path} is a link, and nothing is read through one"));
                }
                Held::Dir | Held::Other => {}
            }
        }
        Ok(files)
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
        if !self.places.stub {
            for held in [self.places.brew.join("bin"), self.places.brew.join("sbin")] {
                path.push(":");
                path.push(held);
            }
            path.push(":/usr/local/bin");
        }
        path.push(":/usr/bin:/bin");
        if !self.places.stub {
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
        wiring.push((
            "NIWA_DRILL_REMOTES".to_string(),
            self.places.remotes.clone().into(),
        ));
        // The shims read these for the contract facts `{host}` and
        // `{hardware}`, the way they read the remotes above.
        if let Some(identity) = &self.identity {
            wiring.push(("NIWA_DRILL_HOST".to_string(), identity.host.clone().into()));
            wiring.push((
                "NIWA_DRILL_HARDWARE".to_string(),
                identity.hardware.clone().into(),
            ));
        }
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
        if !self.places.stub {
            return self.root().join(PROFILE).into();
        }
        std::env::var_os("LLVM_PROFILE_FILE")
            .unwrap_or_else(|| OsString::from(self.root().join(PROFILE)))
    }
}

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

/// The directory that stands for upstream: beside the machines on a
/// stub scenario's ground, and under the runner's corner of a real
/// machine.
const REMOTES: &str = "remotes";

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
        // would otherwise reach the shell that plants the machine. A link
        // that leads to no program is passed over on PATH, so the tool
        // would resolve to the real one unrecorded; `test -x` follows the
        // link, and under `set -e` a failed test stops the planting.
        let link = quoted(&places.tools.join(tool).display().to_string());
        let _ = writeln!(script, "ln -sf {shim} {link}\ntest -x {link}");
    }
    script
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

/// What the transport said when it could not put the question at all.
fn unanswered(response: &Response) -> String {
    match response {
        Response::Unanswered(happened) => happened.clone(),
        _ => "the machine answered a different question".to_string(),
    }
}

/// A file the build made, put on the machine as one of its own: the
/// binary the scenarios drive, and the shim every tool leads to.
///
/// `niwa uninstall` removes the file `current_exe()` names, and the
/// developer's build is not a drill's to delete. A rebuild replaces
/// the build's files, and a machine must not lose its shim in the
/// middle of a run.
///
/// The machine gets a copy, never a second name for the build's file.
/// macOS checks a program when it starts, and the kernel may name the
/// file by any of its names. A file with a name in each machine lets
/// that check read it by the name in a machine already deleted. The
/// read fails and the system kills the process. A copy costs about a
/// second over the stub suite, and on APFS it is a clone that takes no
/// disk.
pub fn stand_in(built: &Path, stood: &Path) -> Result<(), String> {
    std::fs::copy(built, stood).map(drop).map_err(|error| {
        format!(
            "{} was not put on the machine at {}: {error}",
            built.display(),
            stood.display()
        )
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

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
            .arrange(&planting(
                &places,
                &shim,
                share.path(),
                contracts.inventoried(),
            ))
            .unwrap();

        let mut linked: Vec<String> = std::fs::read_dir(&places.tools)
            .unwrap()
            .map(|found| found.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        linked.sort();
        let mut wanted: Vec<String> = contracts.inventoried().map(ToString::to_string).collect();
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
            stub: false,
            root: root.to_path_buf(),
            remotes: root.join(REMOTES),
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
        let (_ground, here) = stub_machine("the-two-places-a-stub-keeps-apart");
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
            identity: None,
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
            identity: None,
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
            identity: None,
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
            identity: None,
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
        let (_ground, machine) = stub_machine("the-path-a-stub-has");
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
        let (_ground, machine) = stub_machine("the-inventory-a-stub-takes");
        assert!(machine.control().join("inventory.json").is_file());
        assert!(!machine.control().join("record.json").exists());
    }

    /// One machine on this computer, built the way a scenario's own
    /// is, and the ground it stands on.
    fn stub_machine(id: &str) -> (Ground, Machine) {
        let ground = Ground::new(id).unwrap();
        let machine = standing_on(&ground, None, 0, crate::probe::tests::shim());
        (ground, machine)
    }

    /// A machine whose shim is not there would stand on links that
    /// lead nowhere, so it is refused before any step runs. The
    /// refusal names the file and says how to make it.
    #[test]
    fn a_machine_whose_shim_is_missing_is_refused() {
        let repo = Path::new(crate::REPO);
        let empty = tempfile::tempdir().unwrap();
        let missing = empty.path().join("niwa-drill-shim");
        let contracts = Contracts::load(&repo.join("drills/contracts"), missing.clone()).unwrap();
        let ground = Ground::new("a-missing-shim").unwrap();
        let Err(unbuilt) = Machine::new(
            &contracts,
            Vec::new(),
            &repo.join("target/debug/niwa"),
            &[],
            World::Stub,
            Standing::Own(ground.plot(None, 0)),
        ) else {
            panic!("a machine on a missing shim was built");
        };
        assert!(
            unbuilt
                .happened
                .contains(&format!("{} was not put on the machine", missing.display())),
            "{}",
            unbuilt.happened
        );
        assert!(
            unbuilt
                .next
                .as_deref()
                .is_some_and(|next| next.contains("cargo build")),
            "{:?}",
            unbuilt.next
        );
    }

    /// A shim that is not a program would leave every tool's link
    /// leading to nothing a PATH search runs. The refusal names the
    /// link and the file it leads to.
    #[test]
    fn a_machine_whose_shim_does_not_run_is_refused() {
        let repo = Path::new(crate::REPO);
        let held = tempfile::tempdir().unwrap();
        let text = held.path().join("niwa-drill-shim");
        std::fs::write(&text, "not a program").unwrap();
        let contracts = Contracts::load(&repo.join("drills/contracts"), text).unwrap();
        let ground = Ground::new("a-shim-that-does-not-run").unwrap();
        let Err(unbuilt) = Machine::new(
            &contracts,
            Vec::new(),
            &repo.join("target/debug/niwa"),
            &[],
            World::Stub,
            Standing::Own(ground.plot(None, 0)),
        ) else {
            panic!("a machine on a shim that does not run was built");
        };
        let own = shim(&ground.plot(None, 0).root);
        assert!(unbuilt.happened.contains("/bin/"), "{}", unbuilt.happened);
        assert!(
            unbuilt.happened.contains(&format!(
                "leads to {}, which is not an executable file",
                own.display()
            )),
            "{}",
            unbuilt.happened
        );
        assert!(unbuilt.next.is_some());
    }

    /// Every tool leads to the machine's own shim. The build's file can
    /// go away in the middle of a run, as `cargo clean` or a rebuild
    /// takes it, and each tool still resolves to the shim the machine
    /// was built with and never to the real tool behind it.
    #[test]
    fn a_machine_keeps_its_shim_when_the_build_loses_it() {
        use std::os::unix::fs::PermissionsExt as _;
        let repo = Path::new(crate::REPO);
        let target = tempfile::tempdir().unwrap();
        let built = target.path().join("niwa-drill-shim");
        std::fs::copy(crate::probe::tests::shim(), &built).unwrap();
        let contracts = Contracts::load(&repo.join("drills/contracts"), built.clone()).unwrap();
        let ground = Ground::new("a-shim-the-build-lost").unwrap();
        let machine = Machine::new(
            &contracts,
            Vec::new(),
            &repo.join("target/debug/niwa"),
            &[],
            World::Stub,
            Standing::Own(ground.plot(None, 0)),
        )
        .unwrap_or_else(|unbuilt| panic!("{}", unbuilt.happened));
        std::fs::remove_file(&built).unwrap();
        let own = shim(machine.root());
        assert!(own.starts_with(machine.root()), "{}", own.display());
        for tool in contracts.inventoried() {
            let link = machine.places.tools.join(tool);
            assert_eq!(std::fs::read_link(&link).unwrap(), own, "{tool}");
            let led = std::fs::metadata(&link).unwrap();
            assert!(
                led.is_file() && led.permissions().mode() & 0o111 != 0,
                "{tool} no longer leads to a program"
            );
        }
    }

    /// A file stood on a machine has one name, in that machine alone.
    /// The system checks a program by one of its file's names when it
    /// starts, and a name in a machine already deleted gets it killed.
    #[test]
    fn a_stood_file_is_a_file_of_its_own() {
        use std::os::unix::fs::MetadataExt as _;
        let target = tempfile::tempdir().unwrap();
        let built = target.path().join("niwa-drill-shim");
        std::fs::copy(crate::probe::tests::shim(), &built).unwrap();
        let before = std::fs::metadata(&built).unwrap();
        let stood = target.path().join("stood");
        stand_in(&built, &stood).unwrap();
        let after = std::fs::metadata(&built).unwrap();
        let own = std::fs::metadata(&stood).unwrap();
        assert_eq!(own.nlink(), 1, "the stood file has another name");
        assert_ne!(own.ino(), after.ino(), "the stood file is the built file");
        assert_eq!(
            after.nlink(),
            before.nlink(),
            "the built file gained a name"
        );
        assert_eq!(
            std::fs::read(&stood).unwrap(),
            std::fs::read(&built).unwrap()
        );
    }

    /// The machine at this place on a ground, its tools linked to this
    /// shim.
    fn standing_on(ground: &Ground, name: Option<&str>, place: usize, shim: PathBuf) -> Machine {
        let repo = Path::new(crate::REPO);
        let contracts = Contracts::load(&repo.join("drills/contracts"), shim).unwrap();
        Machine::new(
            &contracts,
            Vec::new(),
            &repo.join("target/debug/niwa"),
            &[],
            World::Stub,
            Standing::Own(ground.plot(name, place)),
        )
        .unwrap()
    }

    /// What the three tools that name a machine answer on it.
    fn names(machine: &Machine) -> Vec<String> {
        machine.at_step(1, None, false).unwrap();
        [
            "scutil --get LocalHostName",
            "uname -n",
            "ioreg -rd1 -c IOPlatformExpertDevice",
        ]
        .iter()
        .map(|command| {
            let answered = crate::spawn::piped(machine.shell(command), None, STUB.hand)
                .ok()
                .unwrap();
            assert_eq!(answered.code, 0, "{command}: {}", answered.text);
            answered.text
        })
        .collect()
    }

    fn platform(id: &str) -> String {
        format!("    | \"IOPlatformUUID\" = \"00000000-0000-0000-0000-{id}\"\n")
    }

    /// A machine its scenario gave no name answers `drillhost` and the
    /// hardware id ending in D411, byte for byte, the values every
    /// snapshot and stamp fixture holds. Two named machines on
    /// one ground answer with names and ids of their own, and share
    /// the one remotes directory.
    #[test]
    fn each_machine_answers_to_its_own_name_and_id() {
        let shim = crate::probe::tests::shim();
        let ground = Ground::new("the-names-machines-answer-to").unwrap();
        let unnamed = standing_on(&ground, None, 0, shim.clone());
        assert_eq!(
            names(&unnamed),
            [
                "drillhost\n".to_string(),
                "drillhost\n".to_string(),
                platform("00000000D411")
            ]
        );
        let ground = Ground::new("two-machines-on-one-ground").unwrap();
        let alpha = standing_on(&ground, Some("alpha"), 0, shim.clone());
        let beta = standing_on(&ground, Some("beta"), 1, shim);
        assert_eq!(
            names(&alpha),
            [
                "alpha\n".to_string(),
                "alpha\n".to_string(),
                platform("00000000D411")
            ]
        );
        assert_eq!(
            names(&beta),
            [
                "beta\n".to_string(),
                "beta\n".to_string(),
                platform("00000000D412")
            ]
        );
        assert_eq!(alpha.places.remotes, beta.places.remotes);
        assert_ne!(alpha.root(), beta.root());
    }

    /// The detach the piped installer runs under, handed `sh -c`.
    fn detached(perl: &[&str], command: &str) -> crate::spawn::Transcript {
        let mut spawned = Command::new("/usr/bin/perl");
        spawned
            .args(perl)
            .args(["-e", DETACHED, "/bin/sh", "-c", command])
            .env_clear();
        crate::spawn::piped(spawned, None, Duration::from_secs(10))
            .ok()
            .unwrap()
    }

    /// A detach that works hands back the command's own exit. One that
    /// fails exits a code of its own, and the installer never exits
    /// with it. A session leader may not start a new session, so a
    /// perl that already leads one and then runs the detach is refused.
    #[test]
    fn a_failed_detach_exits_a_code_of_its_own() {
        assert_eq!(detached(&[], "exit 1").code, 1);
        let leader = [
            "-e",
            "use POSIX; POSIX::setsid() > 0 or die; exec @ARGV or die",
            "/usr/bin/perl",
        ];
        let refused = detached(&leader, "exit 0");
        assert_eq!(refused.code, DETACH_FAILED);
        assert!(refused.text.starts_with("setsid: "), "{}", refused.text);
    }

    /// The piped installer and every process it started die at the
    /// deadline, and the step says so within a second of it. The first
    /// stand-in leaves a child behind in its group and waits on
    /// another. The second exits at once and leaves its child holding
    /// the pipes. A kill of the detach alone would leave the children
    /// holding them for their whole ten seconds.
    #[test]
    fn a_detached_command_dies_whole_at_its_deadline() {
        for stand_in in ["sleep 10 & sleep 10", "sleep 10 & exit 0"] {
            let held = tempfile::tempdir().unwrap();
            let led = held.path().join("leader");
            let mut spawned = Command::new("/usr/bin/perl");
            spawned
                .args(["-e", DETACHED, "/bin/sh", "-c"])
                .arg(format!("echo $$ >{}; {stand_in}", led.display()))
                .env_clear();
            let started = std::time::Instant::now();
            let trouble = crate::spawn::grouped(spawned, Duration::from_secs(1))
                .err()
                .unwrap();
            let took = started.elapsed();
            assert!(
                took < Duration::from_secs(2),
                "{stand_in}: the step took {took:?}"
            );
            assert!(
                trouble.happened.contains("was killed"),
                "{stand_in}: {}",
                trouble.happened
            );
            // The leader's id is its group's. A killed process can stand
            // a moment longer while launchd reaps it, so the group is
            // asked after until it is gone, for a second at most.
            let leader = std::fs::read_to_string(&led).unwrap();
            let until = std::time::Instant::now() + Duration::from_secs(1);
            let left = loop {
                let mut ps = Command::new("/bin/ps");
                ps.args(["-o", "pid=,command=", "-g", leader.trim()]);
                let left = crate::spawn::piped(ps, None, Duration::from_secs(10))
                    .ok()
                    .unwrap()
                    .text;
                if left.trim().is_empty() || std::time::Instant::now() > until {
                    break left;
                }
                std::thread::sleep(Duration::from_millis(50));
            };
            assert!(
                left.trim().is_empty(),
                "{stand_in}: still standing:\n{left}"
            );
        }
    }

    /// A hand step's command and the child it waits on die at the
    /// deadline, and the step says so within a second of it.
    #[test]
    fn a_hand_command_dies_whole_at_its_deadline() {
        let shim = crate::probe::tests::shim();
        let ground = Ground::new("a-hand-command-dies-whole").unwrap();
        let machine = standing_on(&ground, None, 0, shim);
        let led = machine.root().join("leader");
        let started = std::time::Instant::now();
        let trouble = crate::spawn::grouped(
            machine.shell(&format!("echo $$ >{}; sleep 30; true", led.display())),
            Duration::from_secs(1),
        )
        .err()
        .unwrap();
        let took = started.elapsed();
        assert!(took < Duration::from_secs(2), "the step took {took:?}");
        assert!(
            trouble.happened.contains("was killed"),
            "{}",
            trouble.happened
        );
        let leader = std::fs::read_to_string(&led).unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(1);
        let left = loop {
            let mut ps = Command::new("/bin/ps");
            ps.args(["-o", "pid=,command=", "-g", leader.trim()]);
            let left = crate::spawn::piped(ps, None, Duration::from_secs(10))
                .ok()
                .unwrap()
                .text;
            if left.trim().is_empty() || std::time::Instant::now() > until {
                break left;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert!(left.trim().is_empty(), "still standing:\n{left}");
    }

    /// A hand step that ends in time kills nothing. A process it left
    /// running in the background, with its streams elsewhere, is still
    /// there for the next step.
    #[test]
    fn a_hand_command_that_ends_in_time_leaves_its_background_running() {
        let shim = crate::probe::tests::shim();
        let ground = Ground::new("a-hand-command-ends-in-time").unwrap();
        let machine = standing_on(&ground, None, 0, shim);
        let held = machine.root().join("held");
        let answered = crate::spawn::grouped(
            machine.shell(&format!(
                "sleep 5 </dev/null >/dev/null 2>&1 &\necho $! >{}",
                held.display()
            )),
            Duration::from_secs(1),
        )
        .ok()
        .unwrap();
        assert_eq!(answered.code, 0, "{}", answered.text);
        let pid = std::fs::read_to_string(&held).unwrap();
        let mut alive = Command::new("/bin/kill");
        alive.args(["-0", pid.trim()]);
        let standing = crate::spawn::piped(alive, None, Duration::from_secs(10))
            .ok()
            .unwrap()
            .code;
        let mut kill = Command::new("/bin/kill");
        kill.args(["-KILL", pid.trim()]);
        let _ = crate::spawn::piped(kill, None, Duration::from_secs(10));
        assert_eq!(
            standing, 0,
            "the background process did not outlive the step"
        );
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
