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
use crate::inventory::{Behaving, KILL, TAKEN, WOUND_READY, WOUND_RELEASED};
use crate::probe::{Mark, Request, Response, Stat};

/// The machine the scenarios are run against.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum World {
    Stub,
    Real,
}

/// Where this machine keeps what a scenario reaches.
struct Places {
    /// Everything the environment points at sits under this: the
    /// temporary directory, the managed preferences, the package
    /// prefix. A snapshot may hold none of them.
    root: TempDir,
    home: PathBuf,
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
    #[allow(
        dead_code,
        reason = "the boot that hands one of these a host waits on the Local Network grant"
    )]
    Ssh {
        /// `user@address`, as ssh takes it.
        host: String,
        /// The private key the runner authenticates with. It is the
        /// only credential: the guest takes no password.
        key: PathBuf,
        /// The shim, standing on the guest's own disk. A machine at
        /// the far end answers about itself by running it.
        shim: PathBuf,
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
    #[allow(
        dead_code,
        reason = "the tart adapter attests one of these at the VM stage"
    )]
    Cloned { vm: String },
    /// Nothing attests it.
    None,
}

/// How long one exchange with the far end may take.
///
/// A probe walks the guest's own disk and only its answer crosses the
/// wire, and a payload file is a few megabytes. A minute is far past
/// either and short of a connection that has wedged.
const REACH: Duration = Duration::from_mins(1);

pub struct Machine {
    places: Places,
    transport: Transport,
    #[expect(
        dead_code,
        reason = "the teardown that deletes a clone reads it at the VM stage"
    )]
    disposal: Disposal,
    /// The environment every command on this machine runs under, over
    /// and above the places it points at.
    knobs: Vec<(String, String)>,
}

impl Machine {
    /// A home, a bin holding the tools the contracts cover, and the
    /// directories niwa's environment variables point at.
    pub fn new(
        id: &str,
        contracts: &Contracts,
        behaviors: Vec<Behaving>,
        niwa: &Path,
        knobs: &[(String, String)],
        world: World,
    ) -> Result<Self, String> {
        // The stub tier hands out a temporary directory on this
        // computer, and nothing attests that a real machine may be
        // deleted. The refusal comes before anything is built.
        let (transport, disposal) = (Transport::Local, Disposal::None);
        if let Some(refusal) = undisposable(world, &disposal) {
            return Err(refusal);
        }
        let root = tempfile::Builder::new()
            .prefix(&format!("drill-{id}-"))
            .tempdir()
            .map_err(|error| format!("the machine was not built: {error}"))?;
        let home = root.path().join("home");
        for directory in [
            home.clone(),
            root.path().join("bin"),
            root.path().join("tmp"),
            root.path().join("managed"),
        ] {
            std::fs::create_dir_all(&directory)
                .map_err(|error| format!("the machine was not built: {error}"))?;
        }
        contracts.plant(root.path(), behaviors)?;
        let niwa = stand_in(&root.path().join("bin"), niwa)?;
        Ok(Self {
            places: Places { root, home, niwa },
            transport,
            disposal,
            // The scenario's own come last, so one that names a knob
            // every machine sets says what its machine sets it to.
            knobs: contracts
                .knobs()
                .filter_map(|knob| Some((knob.name.clone(), knob.value.clone()?)))
                .chain(knobs.iter().cloned())
                .collect(),
        })
    }

    /// The step the machine is on, and the call the step is killed
    /// after. The shim reads both per invocation, so a behavior
    /// covers one step and healing is that step passing.
    ///
    /// The wound is cleared before every step, including the one that
    /// arms it: the numbers a run's calls take are that run's own, so
    /// a step never counts from where the step before it stopped.
    pub fn at_step(&self, number: usize, kill: Option<u32>) -> Result<(), String> {
        let control = self.control();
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
        std::fs::write(control.join("step"), number.to_string())
            .map_err(|error| format!("the step was not written: {error}"))
    }

    pub fn home(&self) -> &Path {
        &self.places.home
    }

    /// Everything the environment points at sits under this.
    pub fn root(&self) -> &Path {
        self.places.root.path()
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

    /// Leave the machine standing. A failure is worth reading in the
    /// state that produced it, so nothing is swept away first.
    pub fn keep(self) -> PathBuf {
        self.places.root.keep()
    }

    /// The binary this machine's verbs run.
    pub fn niwa(&self) -> &Path {
        &self.places.niwa
    }

    /// One niwa command, wired to this machine and nothing else.
    pub fn command(&self) -> Command {
        self.transport.spawn(self.niwa(), &[], &self.wiring(false))
    }

    /// One command the scenario runs by its own hand.
    ///
    /// `NIWA_DRILL_HAND` is what tells the two apart afterwards. A
    /// shim this command reaches marks its ledger line, so
    /// `expect.calls` counts what niwa asked for and not what the
    /// scenario did to the machine around it.
    pub fn shell(&self, command: &str) -> Command {
        self.transport
            .spawn(Path::new("/bin/sh"), &["-c", command], &self.wiring(true))
    }

    /// One script the machine runs as work of its own, under `knobs`
    /// on top of the environment every command here gets.
    ///
    /// It carries no hand mark. The installer is not niwa and it is
    /// not the scenario's own hand either: what it asks the machine
    /// for is niwa's day one, and the contracts answer for it the way
    /// they answer for a verb.
    pub fn script(&self, script: &Path, args: &[&str], knobs: &[(String, String)]) -> Command {
        let mut wiring = self.wiring(false);
        for (name, value) in knobs {
            wiring.push((name.clone(), value.into()));
        }
        let named = script.display().to_string();
        let mut told = vec![named.as_str()];
        told.extend_from_slice(args);
        self.transport.spawn(Path::new("/bin/sh"), &told, &wiring)
    }

    /// Put these bytes on the machine, making the directories above
    /// them.
    pub fn send(&self, bytes: &[u8], to: &Path) -> Result<(), String> {
        self.transport.send(bytes, to)
    }

    /// Everything the machine holds, as a law reads it.
    pub fn mark(&self) -> Result<Mark, String> {
        match self.ask(&Request::Mark {
            root: spelled(self.root()),
        }) {
            Response::Mark(answered) => answered,
            otherwise => Err(unanswered(&otherwise)),
        }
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

    /// What one file on the machine holds, as text.
    pub fn text(&self, path: &Path) -> Result<String, String> {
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
            Response::Ledger(held) => Ok(held),
            otherwise => Err(unanswered(&otherwise)),
        }
    }

    /// One question, answered where the machine is.
    fn ask(&self, request: &Request) -> Response {
        self.transport.probe(request)
    }

    /// The environment every command on this machine runs under.
    fn wiring(&self, hand: bool) -> Vec<(String, OsString)> {
        let root = self.root();
        let mut path = OsString::from(root.join("bin"));
        path.push(":/usr/bin:/bin");
        let mut wiring: Vec<(String, OsString)> = vec![
            ("HOME".to_string(), self.home().into()),
            ("PATH".to_string(), path),
            ("TERM".to_string(), "xterm-256color".into()),
            ("LANG".to_string(), "en_US.UTF-8".into()),
            ("TMPDIR".to_string(), root.join("tmp").into()),
            (
                "NIWA_MANAGED_PREFS".to_string(),
                root.join("managed").into(),
            ),
            ("HOMEBREW_PREFIX".to_string(), root.join("brew").into()),
            // niwa never reads this; the shims do. A shell resolves a
            // bare name and passes that bare name on, so a tool a
            // user command reaches has no directory to find the
            // machine's control directory beside.
            ("NIWA_DRILL_DIR".to_string(), root.join("drill").into()),
            // A pty makes niwa take the terminal path. NO_COLOR keeps
            // the marks and the layout and drops the escape codes, so
            // a snapshot holds what a person sees.
            ("NO_COLOR".to_string(), "1".into()),
            ("LLVM_PROFILE_FILE".to_string(), self.profile()),
        ];
        // The clocks a scenario cannot wait out. drills/contracts/
        // knobs.luau names them and the niwa code that reads them.
        for (name, value) in &self.knobs {
            wiring.push((name.clone(), value.into()));
        }
        if hand {
            wiring.push(("NIWA_DRILL_HAND".to_string(), "1".into()));
        }
        wiring
    }

    /// Instrumented builds tell children where to write coverage
    /// profiles through this variable. Without it an instrumented
    /// child drops a `default_*.profraw` in the working directory, so
    /// a stray one is aimed at the machine instead.
    fn profile(&self) -> OsString {
        std::env::var_os("LLVM_PROFILE_FILE")
            .unwrap_or_else(|| OsString::from(self.root().join("%p-%m.profraw")))
    }
}

impl Transport {
    /// One command, with the whole environment it runs under and
    /// nothing else.
    ///
    /// The remote form clears the guest's own environment with
    /// `env -i`, because an ssh login shell brings one, and asks for
    /// a pty with `-tt`, because a verb a person watches is judged on
    /// what a terminal showed.
    fn spawn(&self, program: &Path, args: &[&str], wiring: &[(String, OsString)]) -> Command {
        match self {
            Self::Local => {
                let mut spawned = Command::new(program);
                spawned.args(args).env_clear();
                for (name, value) in wiring {
                    spawned.env(name, value);
                }
                spawned
            }
            Self::Ssh { host, key, .. } => {
                let mut spawned = dial(host, key);
                spawned.arg("-tt").arg("--").arg("env").arg("-i");
                for (name, value) in wiring {
                    let mut set = OsString::from(format!("{name}="));
                    set.push(value);
                    spawned.arg(set);
                }
                spawned.arg(program).args(args);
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
            Self::Ssh { host, key, .. } => {
                let mut spawned = dial(host, key);
                spawned.arg("--").arg("/bin/sh").arg("-c").arg(laying(to));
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
            Self::Ssh { host, key, shim } => {
                let Ok(asked) = serde_json::to_string(request) else {
                    return Response::Unanswered("the request did not render".to_string());
                };
                let mut spawned = dial(host, key);
                spawned.arg("--").arg(shim).arg("--probe");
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
    spawned
        .arg("-o")
        .arg("BatchMode=yes")
        .arg("-o")
        .arg("StrictHostKeyChecking=no")
        .arg("-o")
        .arg("UserKnownHostsFile=/dev/null")
        .arg("-i")
        .arg(key)
        .arg(host);
    spawned
}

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
fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// Why a real-world run stops before it starts.
///
/// The rule is the machine, not the intent: a scenario may only run
/// where it can throw the machine away afterwards, and in the real
/// world that means a clone something made and will delete.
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
fn stand_in(bin: &Path, niwa: &Path) -> Result<PathBuf, String> {
    let stood = bin.join("niwa");
    if std::fs::hard_link(niwa, &stood).is_ok() {
        return Ok(stood);
    }
    std::fs::copy(niwa, &stood)
        .map_err(|error| format!("the binary was not put on the machine: {error}"))?;
    Ok(stood)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn far() -> Transport {
        Transport::Ssh {
            host: "admin@192.168.64.5".to_string(),
            key: PathBuf::from("/keys/drills"),
            shim: PathBuf::from("/Users/admin/.niwa-drill/niwa-drill-shim"),
        }
    }

    fn argv(spawned: &Command) -> Vec<String> {
        spawned
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    /// Every ssh a drill makes, before the work: no prompt, no
    /// `known_hosts`, and the one key that authenticates the runner.
    const DIALED: [&str; 7] = [
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=no",
        "-o",
        "UserKnownHostsFile=/dev/null",
        "-i",
    ];

    /// The far end, as the drills will reach it: a key, no prompt, a
    /// pty, and the machine's own environment in place of the guest's.
    #[test]
    fn a_remote_command_carries_the_wiring_ssh_would_otherwise_drop() {
        let wiring = [("HOME".to_string(), OsString::from("/Users/admin"))];
        let spawned = far().spawn(Path::new("niwa"), &["plan", "--json"], &wiring);
        assert_eq!(spawned.get_program(), "ssh");
        let mut wanted: Vec<String> = DIALED.iter().map(ToString::to_string).collect();
        wanted.extend(
            [
                "/keys/drills",
                "admin@192.168.64.5",
                "-tt",
                "--",
                "env",
                "-i",
                "HOME=/Users/admin",
                "niwa",
                "plan",
                "--json",
            ]
            .map(ToString::to_string),
        );
        assert_eq!(argv(&spawned), wanted);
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

    /// A machine at the far end answers about itself by running the
    /// shim that stands on its own disk.
    #[test]
    fn a_remote_probe_runs_the_shim_on_the_guests_own_disk() {
        let Transport::Ssh { host, key, shim } = far() else {
            panic!("the transport is the far end");
        };
        let mut spawned = dial(&host, &key);
        spawned.arg("--").arg(&shim).arg("--probe");
        let mut wanted: Vec<String> = DIALED.iter().map(ToString::to_string).collect();
        wanted.extend(
            [
                "/keys/drills",
                "admin@192.168.64.5",
                "--",
                "/Users/admin/.niwa-drill/niwa-drill-shim",
                "--probe",
            ]
            .map(ToString::to_string),
        );
        assert_eq!(argv(&spawned), wanted);
    }

    /// A local command is the program itself, under that environment
    /// and no other.
    #[test]
    fn a_local_command_runs_the_program_with_the_environment_cleared() {
        let wiring = [("HOME".to_string(), OsString::from("/tmp/drill-x/home"))];
        let spawned = Transport::Local.spawn(Path::new("/bin/sh"), &["-c", "true"], &wiring);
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
                    vm: "drill-four-answers".to_string()
                }
            )
            .is_none()
        );
        let refused = undisposable(World::Real, &Disposal::None).unwrap();
        assert!(refused.contains("thrown away"), "{refused}");
    }
}
