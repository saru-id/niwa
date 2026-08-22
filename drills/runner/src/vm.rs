//! The tart adapter: what this computer holds, and what a run does to
//! a guest.
//!
//! Nothing here boots anything by itself. Every function either builds
//! the argv `tart` is given or decides what to do with what tart said,
//! so what the adapter does is readable and testable on a computer
//! with no guest on it at all.
//!
//! The file is in two halves. This one is what `doctor.rs` reads about
//! this computer. `drive` is what a run does to a guest, from the
//! clone to the teardown.
//!
//! A guest is reached over ssh and never through an agent: the vanilla
//! image carries none. `transport.rs` holds that transport; this file
//! holds the machine it reaches.

use std::path::Path;
use std::process::{Command, ExitCode};

use serde::Deserialize;

/// The tart the drills are written against.
///
/// A version is pinned rather than floored because the argv below is
/// the whole interface: `tart ip --wait` and `tart run --dir` are what
/// a run rests on, and a release that renamed either would boot a
/// guest and then fail somewhere further in.
pub const PIN: &str = "2.32.1";

/// What the real-world tier is allowed to take from the disk.
///
/// One clone of the pinned image is about 30 GB of unique blocks once
/// it has been written to, and two run at once. A hundred leaves room
/// for the images themselves and for a kept failure.
pub const BUDGET_GB: u64 = 100;

/// Every clone a run makes is named with this in front, so a leftover
/// is one `tart list` away from being recognized as the drills' own.
pub const PREFIX: &str = "drill-";

/// One virtual machine, as `tart list` reports it.
#[derive(Deserialize)]
pub struct Listed {
    /// `OCI` for an image pulled from a registry, `local` for one
    /// built or cloned here.
    #[serde(rename = "Source")]
    pub source: String,
    #[serde(rename = "Name")]
    pub name: String,
    /// The disk this one actually occupies, in gigabytes. A clone
    /// shares its blocks with the image until it writes to them.
    #[serde(rename = "Size")]
    pub size: u64,
    #[serde(rename = "Running")]
    pub running: bool,
}

/// `tart --version`.
pub fn version() -> Vec<String> {
    vec!["--version".to_string()]
}

/// `tart list`, as JSON rather than as columns: a column layout is a
/// tool's screen, and a screen is not an interface.
pub fn list() -> Vec<String> {
    ["list", "--format", "json"]
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// One tart invocation, ready to spawn.
pub fn tart(argv: &[String]) -> Command {
    let mut spawned = Command::new("tart");
    spawned.args(argv);
    spawned
}

/// The version tart answered with, out of what it printed.
pub fn spoken(printed: &str) -> String {
    printed.trim().to_string()
}

/// Every machine `tart list` reported, or why the list could not be
/// read.
pub fn listed(printed: &str) -> Result<Vec<Listed>, String> {
    serde_json::from_str(printed)
        .map_err(|error| format!("what tart list printed is not a list of machines: {error}"))
}

/// The clones the drills made and did not take away.
///
/// A leftover is the drills' own by its name and local by its source:
/// an image pulled from a registry is nobody's leftover, whatever it
/// is called.
pub fn leftovers(machines: &[Listed]) -> Vec<&Listed> {
    machines
        .iter()
        .filter(|held| held.name.starts_with(PREFIX) && !held.source.eq_ignore_ascii_case("oci"))
        .collect()
}

/// Is this image on the machine, by the exact name a pin spells?
pub fn holds(machines: &[Listed], name: &str) -> bool {
    machines.iter().any(|held| held.name == name)
}

/// `drills doctor --reap`: take away every clone an earlier run left
/// standing.
///
/// It is never automatic. A kept machine is kept because somebody is
/// going to read it, and a run that swept one away on its way past
/// would take the evidence with it.
pub fn reap(repo: &Path, machines: &[Listed]) -> ExitCode {
    let left = leftovers(machines);
    if left.is_empty() {
        println!("✓ machines · no drill clone is left standing");
        return ExitCode::SUCCESS;
    }
    let mut failed = 0usize;
    let mut swept = 0usize;
    for held in left {
        let mut taken = Vec::new();
        if held.running {
            taken.push(drive::stop(&held.name));
        }
        taken.push(drive::delete(&held.name));
        let mut trouble = None;
        for argv in &taken {
            if let Err(happened) = ran(argv) {
                trouble = Some(happened);
                break;
            }
        }
        match trouble {
            None => {
                let keys = repo.join(crate::real::UNDER).join("keys");
                let _ = std::fs::remove_file(keys.join(&held.name));
                let _ = std::fs::remove_file(keys.join(format!("{}.pub", held.name)));
                swept += 1;
                println!("✓ {} · taken away ({} GB freed)", held.name, held.size);
            }
            Some(happened) => {
                failed += 1;
                // A reap acts, so it never says nothing was touched. It
                // says what it left: this clone stopped but standing,
                // and the ones swept before it gone.
                let left_behind = if held.running {
                    format!("{} is stopped but still there", held.name)
                } else {
                    format!("{} is still there", held.name)
                };
                let swept_so_far = if swept == 0 {
                    String::new()
                } else {
                    format!(
                        ", and {swept} clone{} before it were taken away",
                        if swept == 1 { "" } else { "s" }
                    )
                };
                println!(
                    "{}",
                    crate::report::refused(
                        &format!("taking away {}", held.name),
                        &happened,
                        "run tart delete <name> by hand and fix what it says",
                        &format!("{left_behind}{swept_so_far}"),
                    )
                );
            }
        }
    }
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// One tart invocation a reap makes, and whether it did what it said.
///
/// A reap runs the same stop and delete a run's own teardown does,
/// and is held to the same deadline: it is one operation.
fn ran(argv: &[String]) -> Result<(), String> {
    crate::spawn::ran(tart(argv), None, drive::TART)
        .map(|_| ())
        .map_err(|failed| {
            if failed.happened.is_empty() {
                format!(
                    "tart {} exited {} · {}",
                    argv.join(" "),
                    failed.code,
                    failed.text.trim()
                )
            } else {
                failed.happened
            }
        })
}

/// What a run does to a guest, from the clone to the teardown.
///
/// Every decision is a function of its own, so what the adapter does
/// is readable and testable on a computer with no guest on it at all.
/// The boots are in `Running::boot`, and everything it calls is
/// frozen by the tests at the foot of the module.
pub mod drive {
    use std::net::{SocketAddr, TcpStream};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, Instant};

    use crate::scenario::Turn;
    use crate::spawn;

    /// How many guests may run at once.
    ///
    /// macOS refuses to start a third macOS guest, whatever asks. The
    /// permit is here so a run queues instead of meeting that refusal
    /// in the middle of a scenario.
    pub const PERMITS: usize = 2;

    /// How long a clone may take to answer with an address. A cold
    /// boot of the pinned image reaches the network in about ninety
    /// seconds on the machine the real-world drills run on; two minutes
    /// covers a slow one and ends a wedged one.
    pub const BOOT: Duration = Duration::from_mins(2);

    /// How long a booted guest is left alone before a scenario
    /// touches it.
    ///
    /// A Mac that has just logged in is still writing its own
    /// `~/Library`, and a law that read the machine through that
    /// would fail on the system's work rather than on niwa's. Thirty
    /// seconds is where that writing stops on the pinned image.
    pub const SETTLE: Duration = Duration::from_secs(30);

    /// How much of a scenario's id a clone's name carries. A generated
    /// case's id runs long, and a name a person cannot read off a
    /// report is a name they cannot retype into `tart run`. Thirty-two
    /// characters is long enough to tell one case's clone from another
    /// and short enough to retype.
    const NAME_CAP: usize = 32;

    /// One thing a scenario's machine gets when its verdict is in.
    #[derive(Debug, PartialEq, Eq)]
    pub enum Teardown {
        Stop,
        Delete,
    }

    /// Why a guest is not up.
    ///
    /// The two are different machines to fix. The gate is this
    /// computer refusing the route before the packet leaves, and no
    /// guest can answer through it; everything else is the guest. The
    /// reason is a type rather than a sentence, so `doctor` reads what
    /// happened rather than the words it was written in.
    pub enum Unbooted {
        /// The guest took an address and the operating system refused
        /// to route to it. That is the Local Network permission.
        Gate(String),
        /// The clone, the boot, or the key the guest never took.
        Cold(String),
    }

    impl Unbooted {
        /// What happened, for a report that answers the four
        /// questions.
        pub fn happened(&self) -> &str {
            match self {
                Self::Gate(happened) | Self::Cold(happened) => happened,
            }
        }
    }

    /// Copy an image into a clone of its own. tart clones copy on
    /// write, so this costs no disk and no time.
    pub fn clone(image: &str, into: &str) -> Vec<String> {
        vec!["clone".to_string(), image.to_string(), into.to_string()]
    }

    /// Boot a clone with no window, with the payload mounted
    /// read-only.
    ///
    /// The guest copies the payload onto its own disk at first
    /// contact. A run that drove niwa straight off the share would be
    /// measuring a filesystem the real world does not have, and the
    /// share is read-only so nothing a scenario does can reach back
    /// out of the guest.
    pub fn run(name: &str, payload: &Path) -> Vec<String> {
        vec![
            "run".to_string(),
            "--no-graphics".to_string(),
            format!("--dir=payload:{}:ro", payload.display()),
            name.to_string(),
        ]
    }

    /// Wait for a clone to hold an address. This is the boot: an
    /// address is the first thing a guest offers that the runner can
    /// act on.
    pub fn ip(name: &str) -> Vec<String> {
        vec![
            "ip".to_string(),
            "--wait".to_string(),
            BOOT.as_secs().to_string(),
            name.to_string(),
        ]
    }

    pub fn stop(name: &str) -> Vec<String> {
        vec!["stop".to_string(), name.to_string()]
    }

    pub fn delete(name: &str) -> Vec<String> {
        vec!["delete".to_string(), name.to_string()]
    }

    /// The name this scenario's clone carries.
    ///
    /// It is the scenario's own id behind the prefix, so a person
    /// reading a failure knows which clone the report means without
    /// looking anything up, and a nonce, because a scenario retried
    /// on a fresh machine has two clones alive at once.
    pub fn named(id: &str, nonce: u64) -> String {
        let held: String = id
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .take(NAME_CAP)
            .collect();
        format!("{}{}-{nonce}", super::PREFIX, held.trim_matches('-'))
    }

    /// Does this scenario keep the machine it failed on?
    ///
    /// The first failure of a run keeps its machine, because that is
    /// the one a person is about to go and read. Keeping every
    /// failure of a wide run would fill the disk with guests nobody
    /// opens, so the rest are taken down and answer through their
    /// artifacts. `--keep` is for the run where every failure
    /// matters.
    ///
    /// A machine another one is about to answer for is `real.rs`'s
    /// own case, and it keeps nothing: the report a person reads
    /// after a retry is the second machine's.
    pub const fn keeps_machine(green: bool, first: bool, all: bool) -> bool {
        !green && (first || all)
    }

    /// What happens to one scenario's clone, in order.
    ///
    /// A kept machine is stopped and never deleted, so `tart run`
    /// opens it again where it stood. Everything else goes away. What
    /// a failure leaves is already on this computer by the time any
    /// of this runs: `real.rs` pulls the artifacts first, because a
    /// guest that is already gone answers nothing.
    pub fn teardown(kept: bool) -> Vec<Teardown> {
        if kept {
            return vec![Teardown::Stop];
        }
        vec![Teardown::Stop, Teardown::Delete]
    }

    /// How long one `tart` invocation that is not a boot may take. A
    /// clone is copy on write and a delete unlinks; a minute is far
    /// past either and ends a tart that has wedged. `doctor --reap`
    /// runs the same stop and delete and holds them to the same number:
    /// it is one operation whoever runs it.
    pub const TART: Duration = Duration::from_mins(1);

    /// How often the runner knocks on the guest's ssh port. A boot is
    /// minutes long, so a second between knocks costs nothing and
    /// places the answer to the second.
    const KNOCK: Duration = Duration::from_secs(1);

    /// How long one knock waits for an answer.
    ///
    /// A guest still booting drops the packet and the connection
    /// times out; a guest behind the Local Network gate refuses the
    /// route at once. Telling those two apart is what `doctor` reads,
    /// so the wait has to be long enough that a slow answer is not
    /// mistaken for a refusal. A round trip on the local network is
    /// milliseconds, so two seconds is far past a real answer and short
    /// enough that a boot's worth of knocks does not add up.
    const ANSWER: Duration = Duration::from_secs(2);

    /// How long the runner waits for the guest to take its key. One
    /// password prompt and one `printf`, over a connection that is
    /// already up.
    const KEYING: Duration = Duration::from_mins(1);

    /// What the guest prints once it has taken the key. It is
    /// deliberately not a word any part of ssh's own output holds.
    const KEYED: &str = "the-key-is-in";

    /// A guest that is up: the clone it is, the address it answered
    /// on, and the `tart run` holding it open.
    ///
    /// It is also what owns the clone. From the moment `tart clone`
    /// answers there is a machine on this computer, and this holds
    /// it: a boot that never finished takes the clone, the child and
    /// the key pair away as it drops, so no way out of `boot` leaves
    /// a guest behind.
    pub struct Running {
        pub name: String,
        pub ip: String,
        /// The private key the runner authenticates with. It is the
        /// only credential the guest takes from here on.
        pub key: PathBuf,
        /// The `tart run` that holds the guest open. A guest whose
        /// run is gone is a guest that is gone.
        held: Option<Child>,
        /// Whether the clone has already been taken away. Dropping is
        /// the last chance to take one away, and it must not repeat
        /// what `taken` has done.
        gone: bool,
    }

    /// Everything a boot needs to know about the image it is cloning.
    pub struct Pin<'a> {
        /// The image as tart knows it, digest and all.
        pub image: &'a str,
        pub user: &'a str,
        pub password: &'a str,
    }

    impl Running {
        /// Clone the image, boot it, and come back when the guest
        /// answers to a key of its own.
        ///
        /// The order is what makes the report honest. A clone that
        /// never took an address never booted; one that took an
        /// address and refused port 22 at once is the Local Network
        /// gate; one that took an address and never answered is still
        /// booting. Each of the three says so.
        pub fn boot(pin: &Pin, name: &str, payload: &Path, keys: &Path) -> Result<Self, Unbooted> {
            ran(&clone(pin.image, name), TART).map_err(Unbooted::Cold)?;
            // The clone exists from here, so the guest owns it before
            // anything else is tried. Every way out of this function
            // that is not a booted guest drops it, and dropping it is
            // what takes the clone away.
            let mut guest = Self {
                name: name.to_string(),
                ip: String::new(),
                key: keys.join(name),
                held: None,
                gone: false,
            };
            let mut held = Command::new("tart");
            held.args(run(name, payload))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            guest.held =
                Some(held.spawn().map_err(|error| {
                    Unbooted::Cold(format!("the guest was not started: {error}"))
                })?);
            guest.ip = ran(&ip(name), BOOT)
                .map_err(Unbooted::Cold)?
                .trim()
                .to_string();
            guest.reachable()?;
            guest.key(pin).map_err(Unbooted::Cold)?;
            // A Mac that has just logged in is still writing its own
            // ~/Library, and a law that read the machine through that
            // would fail on the system's work rather than on niwa's.
            std::thread::sleep(SETTLE);
            Ok(guest)
        }

        /// `user@address`, as ssh takes it.
        pub fn host(&self, user: &str) -> String {
            format!("{user}@{}", self.ip)
        }

        /// Wait for the guest's ssh port to answer, and say which of
        /// the three things a silence was.
        ///
        /// A route the operating system will not carry is the gate. A
        /// port that answers with a refusal is a guest that is up
        /// with no sshd on it, which no permission would mend. A
        /// silence is a guest that is still booting.
        fn reachable(&self) -> Result<(), Unbooted> {
            let address: SocketAddr = format!("{}:22", self.ip)
                .parse()
                .map_err(|_| Unbooted::Cold(format!("{} is no address", self.ip)))?;
            let until = Instant::now() + BOOT;
            let mut unroutable = 0usize;
            let mut refused = 0usize;
            while Instant::now() < until {
                match TcpStream::connect_timeout(&address, ANSWER) {
                    Ok(_) => return Ok(()),
                    // macOS answers a process with no Local Network
                    // permission before the packet ever leaves.
                    Err(error) if gated(&error) => unroutable += 1,
                    Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                        refused += 1;
                    }
                    Err(_) => {}
                }
                std::thread::sleep(KNOCK);
            }
            if unroutable > 0 {
                return Err(Unbooted::Gate(format!(
                    "{} took an address and the route to it was refused {unroutable} times over; \
                     that is the Local Network permission and not the guest",
                    self.name
                )));
            }
            if refused > 0 {
                return Err(Unbooted::Cold(format!(
                    "{} answered port 22 with a refusal {refused} times over, so sshd is not up on \
                     that guest",
                    self.name
                )));
            }
            Err(Unbooted::Cold(format!(
                "{} took an address and never answered on port 22 inside {} seconds",
                self.name,
                BOOT.as_secs()
            )))
        }

        /// Put a key of this run's own into the guest, and use the
        /// password once to do it.
        ///
        /// The vanilla image takes a password and nothing else, so
        /// the first connection is the only one that answers a
        /// prompt. Everything after it is `BatchMode=yes` and this
        /// key: a run that could still fall back to a password would
        /// hang on a prompt nobody is there to answer.
        ///
        /// The same one-shot closes the password window behind it: the
        /// image ships a known password, so once the key is in, password
        /// authentication is turned off. It is best effort, gated on the
        /// account's own passwordless sudo, and never fails the key
        /// install: the key is what a run depends on, and the window is
        /// on the private network tart put the guest on.
        fn key(&self, pin: &Pin) -> Result<(), String> {
            made(&self.key)?;
            let public = std::fs::read_to_string(self.key.with_extension("pub"))
                .map_err(|error| format!("the key the guest is given was not read: {error}"))?;
            let told = format!(
                "mkdir -p ~/.ssh && chmod 700 ~/.ssh && printf '%s\\n' {} >> \
                 ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys && \
                 {{ printf 'PasswordAuthentication no\\nKbdInteractiveAuthentication no\\n' | \
                 sudo -n tee /etc/ssh/sshd_config.d/99-drills-no-password.conf >/dev/null && \
                 sudo -n launchctl kickstart -k system/com.openssh.sshd; }} 2>/dev/null; \
                 echo {KEYED}",
                crate::transport::quoted(public.trim())
            );
            let mut spawned = Command::new("ssh");
            spawned
                .args(FIRST)
                .arg(self.host(pin.user))
                .arg("--")
                .arg(told)
                .env_clear()
                // ssh reads the user's own configuration and agent
                // otherwise, and a drill's connection is the drills'
                // alone.
                .env("HOME", "/var/empty");
            let turns = [
                Turn::Expect("assword:".to_string()),
                Turn::Send(pin.password.to_string()),
                Turn::Expect(KEYED.to_string()),
            ];
            let transcript = spawn::converse(spawned, &turns, KEYING).map_err(|trouble| {
                format!(
                    "{} never took the key this run made: {}",
                    self.name, trouble.happened
                )
            })?;
            if transcript.text.contains(KEYED) {
                return Ok(());
            }
            Err(format!(
                "{} never said it took the key · {}",
                self.name,
                transcript.text.trim()
            ))
        }

        /// Take this guest away: stop it, delete it unless it is
        /// kept, reap the `tart run` holding it open, and take the
        /// key pair with it.
        ///
        /// A kept machine keeps its key, because that key is how the
        /// person reaching it again gets in. What could not be done
        /// is printed; nothing here stops the rest of it happening,
        /// and a guest half taken away is worse than none.
        pub fn taken(mut self, kept: bool) {
            self.away(kept);
        }

        fn away(&mut self, kept: bool) {
            for step in teardown(kept) {
                let done = match step {
                    Teardown::Stop => ran(&stop(&self.name), TART),
                    Teardown::Delete => ran(&delete(&self.name), TART),
                };
                if let Err(happened) = done {
                    eprintln!("  {happened}");
                }
            }
            if let Some(mut held) = self.held.take() {
                let _ = held.wait();
            }
            if !kept {
                let _ = std::fs::remove_file(&self.key);
                let _ = std::fs::remove_file(self.key.with_extension("pub"));
            }
            self.gone = true;
        }
    }

    /// A guest nobody took away is taken away here.
    ///
    /// It is the boot's own safety net: a clone exists from the
    /// moment `tart clone` answers, and a boot that fails after that
    /// point would otherwise leave a machine standing that only
    /// `drills doctor` would ever find.
    impl Drop for Running {
        fn drop(&mut self) {
            if self.gone {
                return;
            }
            self.away(false);
        }
    }

    /// The one connection that answers a prompt: no known-hosts file,
    /// no key of anybody's, and the password the image ships with.
    ///
    /// The agent is shut out here for the reason it is shut out of
    /// every other connection: a guest that refused the person's own
    /// keys first would close the connection before the password was
    /// ever offered.
    const FIRST: [&str; 12] = [
        "-o",
        "LogLevel=ERROR",
        "-o",
        "StrictHostKeyChecking=no",
        "-o",
        "UserKnownHostsFile=/dev/null",
        "-o",
        "PubkeyAuthentication=no",
        "-o",
        "IdentityAgent=none",
        "-o",
        "PreferredAuthentications=password",
    ];

    /// Is this the operating system saying it will not carry the
    /// route at all? That is the Local Network gate's own answer.
    ///
    /// A refused connection is not here. A refusal comes from the
    /// guest's own network stack, which means the packet reached it:
    /// what is missing then is sshd, not the permission.
    fn gated(error: &std::io::Error) -> bool {
        matches!(
            error.kind(),
            std::io::ErrorKind::HostUnreachable | std::io::ErrorKind::NetworkUnreachable
        )
    }

    /// One key pair, for one run and one guest.
    fn made(key: &Path) -> Result<(), String> {
        if let Some(above) = key.parent() {
            std::fs::create_dir_all(above)
                .map_err(|error| format!("the keys directory was not made: {error}"))?;
        }
        // ssh-keygen refuses to overwrite, and a run that reused a
        // name has a key from the run before it.
        let _ = std::fs::remove_file(key);
        let _ = std::fs::remove_file(key.with_extension("pub"));
        let mut spawned = Command::new("ssh-keygen");
        spawned
            .arg("-t")
            .arg("ed25519")
            .arg("-N")
            .arg("")
            .arg("-C")
            .arg("niwa-drills")
            .arg("-q")
            .arg("-f")
            .arg(key)
            .env_clear();
        spawn::ran(spawned, None, TART)
            .map(|_| ())
            .map_err(|failed| {
                if failed.happened.is_empty() {
                    format!(
                        "no key was made for the guest: ssh-keygen exited {} · {}",
                        failed.code,
                        failed.text.trim()
                    )
                } else {
                    failed.happened
                }
            })
    }

    /// One tart invocation, and what it printed.
    fn ran(argv: &[String], deadline: Duration) -> Result<String, String> {
        spawn::ran(super::tart(argv), None, deadline).map_err(|failed| {
            if failed.happened.is_empty() {
                format!(
                    "tart {} exited {} · {}",
                    argv.join(" "),
                    failed.code,
                    failed.text.trim()
                )
            } else {
                format!("tart {} · {}", argv.join(" "), failed.happened)
            }
        })
    }

    /// Where a command the runner runs on a guest starts, when it is
    /// not one scenario's own. It is the guest's own temporary
    /// directory, which is outside every place a mark walks: a tool
    /// that wrote a file where it was started would otherwise write
    /// it into the home a law reads.
    const WORK: &str = "/private/tmp";

    /// One command on a guest that is already up, key-only, and what
    /// it printed.
    ///
    /// It is the runner asking the guest about itself rather than a
    /// scenario running anything: nothing here is recorded and
    /// nothing here is niwa.
    pub fn asked(host: &str, key: &Path, told: &str) -> Result<String, String> {
        let mut spawned = Command::new("ssh");
        spawned
            .args(crate::transport::DIALED)
            .arg(key)
            .arg(host)
            .arg("--")
            .arg(crate::transport::remotely(Path::new(WORK), told))
            .env_clear();
        spawn::ran(spawned, None, TART).map_err(|failed| {
            if failed.happened.is_empty() {
                format!("the guest exited {} · {}", failed.code, failed.text.trim())
            } else {
                failed.happened
            }
        })
    }

    /// Copy what a failure left on the guest back onto this computer,
    /// under `target/drills/real/<scenario>/`.
    ///
    /// A machine that is kept can still be read from here, and a
    /// machine that is not is only this. It is one `tar` over the
    /// connection because the journal and the archive are trees, and
    /// what comes back is bytes rather than text.
    pub fn pull(host: &str, key: &Path, places: &[String], into: &Path) -> Result<(), String> {
        let unpulled = |detail: String| format!("the artifacts were not pulled: {detail}");
        std::fs::create_dir_all(into).map_err(|error| unpulled(error.to_string()))?;
        let held = into.join("machine.tar");
        let file = std::fs::File::create(&held).map_err(|error| unpulled(error.to_string()))?;
        let told = tarring(places);
        let ended = Command::new("ssh")
            .args(crate::transport::DIALED)
            .arg(key)
            .arg(host)
            .arg("--")
            .arg(crate::transport::remotely(Path::new(WORK), &told))
            .stdin(Stdio::null())
            .stdout(Stdio::from(file))
            .stderr(Stdio::null())
            .status()
            .map_err(|error| unpulled(error.to_string()))?;
        if !ended.success() {
            return Err(unpulled(format!("the far end exited {ended}")));
        }
        let opened = Command::new("/usr/bin/tar")
            .arg("xf")
            .arg(&held)
            .current_dir(into)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| unpulled(error.to_string()))?;
        let _ = std::fs::remove_file(&held);
        if opened.success() {
            return Ok(());
        }
        Err(unpulled(format!("the archive did not open: {opened}")))
    }

    /// The one command that archives what a failure left, out of the
    /// paths that are there.
    ///
    /// A path the scenario never made is not an error: what it proves
    /// is that the verb never got that far. So the paths that exist
    /// are gathered first, and gathered into the positional
    /// parameters rather than into a string: the guest's login shell
    /// is zsh, which does not split an unquoted parameter into words,
    /// and a list held in one variable would reach `tar` as a single
    /// path with a space at the front.
    fn tarring(places: &[String]) -> String {
        let listed: Vec<String> = places
            .iter()
            .map(|place| crate::transport::quoted(place))
            .collect();
        format!(
            "set --; for p in {}; do [ -e \"$p\" ] && set -- \"$@\" \"$p\"; done; \
             [ \"$#\" -gt 0 ] || exit 0; tar cf - \"$@\" 2>/dev/null",
            listed.join(" ")
        )
    }

    /// How many guests may run at once, and the queue for them.
    ///
    /// A scenario takes a permit before it clones and gives it back
    /// when its machine is gone, so the count is of guests and not of
    /// threads.
    pub struct Permits {
        free: Mutex<usize>,
        returned: Condvar,
    }

    /// One guest's place. Giving it back is dropping it, so a
    /// scenario that panics does not hold the queue.
    pub struct Permit<'a>(&'a Permits);

    impl Permits {
        pub const fn new(count: usize) -> Self {
            Self {
                free: Mutex::new(count),
                returned: Condvar::new(),
            }
        }

        /// Wait for a place, and take it.
        ///
        /// A poisoned lock is another scenario's panic, and the count
        /// it left is still the count: a permit is a number, not a
        /// machine, and refusing to queue behind a panic would strand
        /// the run.
        pub fn take(&self) -> Permit<'_> {
            let mut free = self
                .free
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            while *free == 0 {
                free = self
                    .returned
                    .wait(free)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            *free -= 1;
            drop(free);
            Permit(self)
        }

        /// How many places are free. It is what the tests below read
        /// the queue through: a permit is a number, and the number is
        /// the only thing about it that can be seen from outside.
        #[cfg(test)]
        pub fn free(&self) -> usize {
            *self
                .free
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        }
    }

    impl Drop for Permit<'_> {
        fn drop(&mut self) {
            let mut free = self
                .0
                .free
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *free += 1;
            // The place is free before anybody is told about it: a
            // waiter woken while this still held the lock would only
            // block again on the way out.
            drop(free);
            self.0.returned.notify_one();
        }
    }

    #[cfg(test)]
    mod tests {
        #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

        use super::*;

        /// A clone's name says which scenario it belongs to, so a
        /// report naming it is a command a person can retype.
        #[test]
        fn a_clone_is_named_after_the_scenario_it_runs() {
            assert_eq!(named("four-answers", 7), "drill-four-answers-7");
            assert_eq!(
                named("003-apply-undo-apply", 1),
                "drill-003-apply-undo-apply-1"
            );
        }

        /// A generated case's id runs long, and a name has to stay
        /// something a person can read off a report and retype.
        #[test]
        fn a_long_id_is_cut_and_still_reads_as_itself() {
            let name = named("a-secret-that-fails-mid-apply-says-what-landed", 2);
            assert_eq!(name, "drill-a-secret-that-fails-mid-apply-sa-2");
            assert!(name.starts_with(super::super::PREFIX));
        }

        /// Every tart invocation a run makes, spelled out. The argv is
        /// the whole interface to tart, so it is frozen here rather
        /// than read off a boot no gate can run.
        #[test]
        fn the_argv_is_what_tart_takes() {
            assert_eq!(
                clone("ghcr.io/cirruslabs/macos-sequoia-vanilla", "drill-x-1"),
                [
                    "clone",
                    "ghcr.io/cirruslabs/macos-sequoia-vanilla",
                    "drill-x-1"
                ]
            );
            assert_eq!(
                run("drill-x-1", Path::new("/tmp/payload")),
                [
                    "run",
                    "--no-graphics",
                    "--dir=payload:/tmp/payload:ro",
                    "drill-x-1"
                ]
            );
            assert_eq!(ip("drill-x-1"), ["ip", "--wait", "120", "drill-x-1"]);
            assert_eq!(stop("drill-x-1"), ["stop", "drill-x-1"]);
            assert_eq!(delete("drill-x-1"), ["delete", "drill-x-1"]);
        }

        /// The wait tart is given and the wait the runner budgets are
        /// one number, so a boot cannot end at one clock and be judged
        /// by the other.
        #[test]
        fn the_boot_wait_is_the_boot_deadline() {
            assert_eq!(ip("drill-x-1")[2], BOOT.as_secs().to_string());
        }

        /// A machine that is kept is stopped where it stood rather
        /// than deleted, so `tart run` opens it again. Every other
        /// machine goes away.
        #[test]
        fn a_kept_machine_stands_and_every_other_one_goes_away() {
            assert_eq!(teardown(true), [Teardown::Stop]);
            assert_eq!(teardown(false), [Teardown::Stop, Teardown::Delete]);
        }

        /// One failure of a run is read, and the rest answer through
        /// their artifacts. A run that asked to keep every machine
        /// keeps every machine.
        #[test]
        fn the_first_failure_of_a_run_is_the_one_that_is_kept() {
            assert!(keeps_machine(false, true, false));
            assert!(!keeps_machine(false, false, false));
            assert!(keeps_machine(false, false, true));
            assert!(!keeps_machine(true, true, true));
        }

        /// What a failure leaves is archived by the guest's own login
        /// shell, which is zsh. zsh splits no unquoted parameter into
        /// words, so a list of paths has to reach `tar` as arguments
        /// and never as one string. The proof is the shell: the
        /// command runs under zsh here, over a tree that holds two of
        /// the three paths it names.
        #[test]
        fn the_artifacts_are_archived_by_a_shell_that_splits_nothing() {
            let machine = tempfile::tempdir().unwrap();
            let held = machine.path().join("state");
            std::fs::create_dir_all(&held).unwrap();
            std::fs::write(held.join("journal.json"), "{}").unwrap();
            std::fs::write(machine.path().join("init.luau"), "return {}").unwrap();
            let places: Vec<String> = ["state", "init.luau", "was-never-made"]
                .iter()
                .map(|name| machine.path().join(name).display().to_string())
                .collect();
            let archive = machine.path().join("machine.tar");
            let ended = Command::new("/bin/zsh")
                .arg("-c")
                .arg(format!(
                    "{} > {}",
                    tarring(&places),
                    crate::transport::quoted(&archive.display().to_string())
                ))
                .status()
                .unwrap();
            assert!(ended.success(), "the archive was refused: {ended}");
            let listed = Command::new("/usr/bin/tar")
                .arg("tf")
                .arg(&archive)
                .output()
                .unwrap();
            let held = String::from_utf8_lossy(&listed.stdout);
            assert!(held.contains("state/journal.json"), "{held}");
            assert!(held.contains("init.luau"), "{held}");
        }

        /// A machine that made none of them is a verb that never got
        /// that far, and there is nothing to archive.
        #[test]
        fn a_machine_that_left_nothing_is_no_failure_of_its_own() {
            let told = tarring(&["/private/tmp/was-never-made".to_string()]);
            let ended = Command::new("/bin/zsh").arg("-c").arg(told).status();
            assert!(ended.unwrap().success());
        }

        /// The permit is a place among the guests, and it comes back
        /// when the scenario that took it is done with it.
        #[test]
        fn a_permit_is_taken_and_given_back() {
            let permits = Permits::new(PERMITS);
            assert_eq!(permits.free(), 2);
            let first = permits.take();
            let second = permits.take();
            assert_eq!(permits.free(), 0);
            drop(first);
            assert_eq!(permits.free(), 1);
            drop(second);
            assert_eq!(permits.free(), 2);
        }

        /// The third scenario waits, and starts the moment one of the
        /// two before it gives its place back. Without the wait it
        /// would meet the operating system's own refusal in the middle
        /// of a scenario.
        #[test]
        fn a_third_guest_waits_for_a_place() {
            let permits = Permits::new(PERMITS);
            let first = permits.take();
            let _second = permits.take();
            std::thread::scope(|scope| {
                let waiting = scope.spawn(|| drop(permits.take()));
                // The place the third one is waiting for.
                drop(first);
                waiting.join().unwrap();
            });
            assert_eq!(permits.free(), 1);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// What `tart list --format json` prints on a computer holding the
    /// pinned image, one clone of it, and one clone left running.
    const LISTED: &str = r#"[
      { "State": "stopped", "Source": "OCI", "Disk": 50,
        "Name": "ghcr.io/cirruslabs/macos-sequoia-vanilla@sha256:57a83b1b",
        "Size": 30, "Running": false },
      { "State": "stopped", "Source": "local", "Disk": 50,
        "Name": "drill-four-answers-7", "Size": 2, "Running": false },
      { "State": "running", "Source": "local", "Disk": 50,
        "Name": "drill-undo-restores-the-file-9", "Size": 4, "Running": true },
      { "State": "stopped", "Source": "local", "Disk": 50,
        "Name": "niwa-lived-in-sequoia", "Size": 41, "Running": false }
    ]"#;

    fn machines() -> Vec<Listed> {
        listed(LISTED).unwrap()
    }

    #[test]
    fn the_argv_this_computer_is_read_with_is_what_tart_takes() {
        assert_eq!(version(), ["--version"]);
        assert_eq!(list(), ["list", "--format", "json"]);
        assert_eq!(tart(&list()).get_program(), "tart");
    }

    #[test]
    fn a_leftover_is_a_local_clone_the_drills_named() {
        let machines = machines();
        let left: Vec<&str> = leftovers(&machines)
            .iter()
            .map(|held| held.name.as_str())
            .collect();
        assert_eq!(
            left,
            ["drill-four-answers-7", "drill-undo-restores-the-file-9"]
        );
        assert_eq!(leftovers(&machines)[1].size, 4);
        assert!(leftovers(&machines)[1].running);
    }

    /// An image the drills pin is found by the whole name a pin
    /// spells, digest and all.
    #[test]
    fn an_image_is_held_by_the_name_the_pin_spells() {
        let machines = machines();
        assert!(holds(
            &machines,
            "ghcr.io/cirruslabs/macos-sequoia-vanilla@sha256:57a83b1b"
        ));
        assert!(holds(&machines, "niwa-lived-in-sequoia"));
        assert!(!holds(
            &machines,
            "ghcr.io/cirruslabs/macos-sequoia-vanilla"
        ));
    }

    /// A list that will not read back is a refusal, not an empty
    /// computer: doctor would otherwise report a clean machine for a
    /// tart it could not understand.
    #[test]
    fn a_list_that_will_not_read_back_is_a_refusal() {
        let refused = listed("tart: command not found").err().unwrap();
        assert!(refused.contains("not a list of machines"), "{refused}");
    }

    #[test]
    fn the_version_is_the_word_tart_printed() {
        assert_eq!(spoken("2.32.1\n"), "2.32.1");
    }
}
