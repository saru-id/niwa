//! How the runner reaches the machine, and who runs the code that
//! answers.
//!
//! The transport decides who runs a scenario's commands: this process
//! for a machine on this computer, the shim at the far end of an ssh
//! connection. The answers are the same bytes either way, which is
//! what makes "the scenario cannot tell" true. Every path this builds
//! is quoted for the one shell that reads it, and every connection is
//! the drills' own key and nothing the person's agent holds.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::probe::{Request, Response};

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

/// How long one exchange with the far end may take.
///
/// A probe walks the guest's own disk and only its answer crosses the
/// wire, and a payload file is a few megabytes. A minute is far past
/// either and short of a connection that has wedged.
const REACH: Duration = Duration::from_mins(1);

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
    pub fn spawn(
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
    pub fn send(&self, bytes: &[u8], to: &Path) -> Result<(), String> {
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
                crate::spawn::ran(spawned, Some(&held), REACH)
                    .map(|_| ())
                    .map_err(|failed| {
                        if failed.happened.is_empty() {
                            format!(
                                "{} was not written: the far end exited {} · {}",
                                to.display(),
                                failed.code,
                                failed.text.trim()
                            )
                        } else {
                            failed.happened
                        }
                    })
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
    pub fn arrange(&self, script: &str) -> Result<(), String> {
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
        crate::spawn::ran(spawned, None, REACH)
            .map(|_| ())
            .map_err(|failed| {
                if failed.happened.is_empty() {
                    format!(
                        "the machine was not arranged: it exited {} · {}",
                        failed.code,
                        failed.text.trim()
                    )
                } else {
                    failed.happened
                }
            })
    }

    /// One question about the machine, answered where the machine is.
    ///
    /// The far end runs the same `probe.rs` this process would have
    /// run, as `niwa-drill-shim --probe`: the request goes in as JSON
    /// and the answer comes back as JSON. ssh may say things of its
    /// own on the way, so the answer is the line that reads back as
    /// one rather than the whole of what came out.
    pub fn probe(&self, request: &Request) -> Response {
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
pub fn shim(work: &Path) -> PathBuf {
    work.join("niwa-drill-shim")
}

/// Where an instrumented build writes its coverage profiles.
///
/// Every command the runner runs on a machine names it, because a
/// build that was not told writes a file into the directory it was
/// started in, and on a real machine a law would read that file as a
/// change to the machine.
pub const PROFILE: &str = "%p-%m.profraw";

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

/// A path as a request spells it. Nothing on a machine is named
/// outside UTF-8, which the mark walk holds every machine to.
pub fn spelled(path: &Path) -> String {
    path.display().to_string()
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

    /// Without this, ssh offers every identity the person's agent
    /// holds before it reaches the one the drills made, and a guest
    /// that refused six of them closes the connection before the
    /// seventh. So the dialed command has to carry exactly one `-i`,
    /// naming the drill's own key, and shut out the agent and the
    /// person's own identities.
    #[test]
    fn a_drill_connection_offers_one_key_and_no_others() {
        let key = Path::new("/private/tmp/niwa-drill/keys/drill-x-1");
        let dialed = argv(&dial("runner@10.0.0.2", key));
        // The one key: every -i, and the word that follows it. There is
        // one, and it is the drill's key.
        let offered: Vec<&str> = dialed
            .iter()
            .zip(dialed.iter().skip(1))
            .filter(|(flag, _)| flag.as_str() == "-i")
            .map(|(_, named)| named.as_str())
            .collect();
        assert_eq!(offered, [key.display().to_string()], "{dialed:?}");
        // No others: the agent and the person's own identities are shut
        // out, and only a public key is ever offered.
        let joined = dialed.join(" ");
        assert!(joined.contains("IdentitiesOnly=yes"), "{joined}");
        assert!(joined.contains("IdentityAgent=none"), "{joined}");
        assert!(
            joined.contains("PreferredAuthentications=publickey"),
            "{joined}"
        );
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

    /// A local command runs under the wired environment and no other.
    /// The clear only shows when the command runs and prints its own
    /// environment: a builder that forgot `env_clear` reports the same
    /// program and argv, so reading those proves nothing. The parent
    /// always holds PATH; a cleared child must not, and the wired HOME
    /// must be the one it sees.
    #[test]
    fn a_local_command_runs_the_program_with_the_environment_cleared() {
        assert!(
            std::env::var_os("PATH").is_some(),
            "the test needs a parent variable to watch for a leak"
        );
        let from = tempfile::tempdir().unwrap();
        let home = from.path().join("home");
        let wiring = [("HOME".to_string(), OsString::from(home.as_os_str()))];
        let printed = Transport::Local
            .spawn(Path::new("/usr/bin/env"), &[], &wiring, from.path())
            .output()
            .unwrap();
        let child = String::from_utf8(printed.stdout).unwrap();
        assert!(
            child
                .lines()
                .any(|line| line == format!("HOME={}", home.display())),
            "the wired HOME did not reach the child: {child}"
        );
        assert!(
            !child.lines().any(|line| line.starts_with("PATH=")),
            "the parent's PATH leaked past env_clear: {child}"
        );
    }
}
