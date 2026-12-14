//! One command a scenario runs: spawn it, read what it showed, and
//! read the exit status, all inside one deadline.
//!
//! A verb a person watches runs on a pseudo-terminal and takes its
//! turns there. A command the scenario runs by its own hand answers
//! no prompts, so it runs on plain pipes.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rexpect::error::Error;
use rexpect::process::{Signal, WaitStatus};
use rexpect::session::{Options, PtySession, spawn_with_options};

use crate::report::{Origin, Trouble};
use crate::scenario::Turn;

/// What the terminal showed, and what the command exited with.
pub struct Transcript {
    pub text: String,
    pub code: i32,
}

/// How long a local command the runner questions may take. A `tart
/// list`, a `df`, an account-database read, a version print: each runs
/// on this computer and answers in well under a second, so thirty
/// seconds is far past any of them and ends one that has wedged.
pub const ASKING: Duration = Duration::from_secs(30);

/// A command that ended badly, in the two ways it can.
///
/// Either it never ran — `happened` says why, and there is no code or
/// output — or it ran and exited nonzero, when `code` and `text` are
/// what it left and `happened` is empty. Each caller reads these into a
/// sentence of its own subject.
pub struct Failed {
    pub code: i32,
    pub text: String,
    pub happened: String,
}

/// Run the command with no terminal, and hand back what it printed, or
/// how it failed.
///
/// It is the plain form behind the runner's own tool calls: a tart
/// invocation, a build step, a fact read off this computer. A verb a
/// scenario runs takes `converse` or `wounded`, which watch a terminal;
/// this one needs only the exit code and the output.
pub fn ran(command: Command, input: Option<&str>, deadline: Duration) -> Result<String, Failed> {
    let transcript = piped(command, input, deadline).map_err(|trouble| Failed {
        code: 0,
        text: String::new(),
        happened: trouble.happened,
    })?;
    if transcript.code == 0 {
        return Ok(transcript.text);
    }
    Err(Failed {
        code: transcript.code,
        text: transcript.text,
        happened: String::new(),
    })
}

/// A child that ignores the first signal is force-killed two seconds
/// later: long enough for an orderly exit, short enough that one
/// stuck command does not hold the whole scenario.
const KILL_GRACE_MS: u64 = 2_000;

/// How often the runner asks a finished command for its exit status.
/// Twenty milliseconds is under the time a person notices and far
/// above the cost of one waitpid.
const STATUS_POLL_MS: u64 = 20;

/// One command on a pseudo-terminal of its own.
///
/// The reader gives every wait the whole deadline, so nothing here
/// bounds the run. The caller's own budget does, checked either side
/// of each wait.
fn session(command: Command, deadline: Duration) -> Result<PtySession, Trouble> {
    let milliseconds = u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX);
    let mut session = spawn_with_options(
        command,
        Options::new()
            .timeout_ms(Some(milliseconds))
            .strip_ansi_escape_codes(true),
    )
    .map_err(|error| {
        Trouble::plain(
            format!("the terminal did not open: {error}"),
            "the step runs niwa on a pseudo-terminal".to_string(),
        )
    })?;
    session.process_mut().set_kill_timeout(Some(KILL_GRACE_MS));
    Ok(session)
}

/// Run the command, answering the prompts the turns name.
///
/// The pty reader restarts the deadline on every wait, so the budget
/// is checked either side of each one, including the wait for the end
/// of output and the poll for the exit status. The runner kills the
/// command at the first overrun, which bounds a conversation by the
/// budget plus one overrunning wait.
pub fn converse(
    command: Command,
    turns: &[Turn],
    deadline: Duration,
) -> Result<Transcript, Trouble> {
    let budget = Instant::now() + deadline;
    let mut session = session(command, deadline)?;

    let mut text = String::new();
    for turn in turns {
        if let Some(overrun) = overrun(&mut session, budget, deadline, &text) {
            return Err(overrun);
        }
        match turn {
            Turn::Expect(wanted) => {
                let before = session
                    .exp_string(&byte_per_char(wanted))
                    .map_err(|error| unanswered(wanted, &error, &text))?;
                text.push_str(&from_byte_per_char(&before));
                text.push_str(wanted);
            }
            // Every prompt reads a line, so the keys carry a newline.
            // The pty keeps its echo off, so the answer joins the
            // transcript here; on a person's terminal the terminal
            // itself shows what they typed.
            //
            // The keys and the newline go in one write. An end of file
            // ends the read the moment it arrives, and a command that
            // exits on it closes the terminal. A newline written after
            // that finds no terminal, and macOS answers the write with
            // an I/O error.
            Turn::Send(keys) => {
                let line = format!("{keys}\n");
                session
                    .send(&line)
                    .and_then(|_| session.flush())
                    .map_err(|error| Trouble {
                        origin: Origin::Machine,
                        happened: format!(
                            "the answer \"{keys}\" did not reach the terminal: {error}"
                        ),
                        expected: "every prompt this scenario names gets an answer".to_string(),
                        seen: Some(as_the_screen_showed(&text)),
                        next: None,
                    })?;
                text.push_str(keys);
                text.push('\n');
            }
        }
    }
    if let Some(overrun) = overrun(&mut session, budget, deadline, &text) {
        return Err(overrun);
    }

    let tail = session.exp_eof().map_err(|error| Trouble {
        origin: Origin::Machine,
        happened: format!("the command never finished: {error}"),
        expected: "the command ends on its own once its prompts are answered".to_string(),
        seen: Some(as_the_screen_showed(&text)),
        next: None,
    })?;
    text.push_str(&from_byte_per_char(&tail));
    match reap(&mut session, budget, deadline, &text)? {
        WaitStatus::Exited(_, code) => Ok(Transcript {
            text: as_the_screen_showed(&text),
            code,
        }),
        WaitStatus::Signaled(_, signal, _) => Err(Trouble {
            origin: Origin::Machine,
            happened: format!("the command was killed by {signal}"),
            expected: "the command exits on its own".to_string(),
            seen: Some(as_the_screen_showed(&text)),
            next: None,
        }),
        other => Err(Trouble {
            origin: Origin::Machine,
            happened: format!("the command ended as {other:?}"),
            expected: "the command exits on its own".to_string(),
            seen: Some(as_the_screen_showed(&text)),
            next: None,
        }),
    }
}

/// Run the command until the machine says one of its calls is frozen,
/// then kill it, and hand back what the terminal showed.
///
/// The order is the whole point. The frozen call has done none of its
/// own work and cannot do any while it stands there, so the run is
/// killed at a place the machine defines rather than a moment a clock
/// does. Nothing is let go until the run is reaped, so the run cannot
/// see the call it was frozen on end.
///
/// Two endings are failures of the scenario rather than of the run: a
/// command that finished never reached the call the wound names, and
/// one still going at its deadline never reached it either.
pub fn wounded(command: Command, deadline: Duration, control: &Path) -> Result<String, Trouble> {
    let budget = Instant::now() + deadline;
    let mut session = session(command, deadline)?;

    let ready = control.join(crate::inventory::WOUND_READY);
    while !ready.exists() {
        if !matches!(session.process().status(), Some(WaitStatus::StillAlive)) {
            let text = session.exp_eof().unwrap_or_default();
            return Err(Trouble {
                origin: Origin::Machine,
                happened: "the run finished before the wound".to_string(),
                expected: "the run makes more calls than the wound allows it".to_string(),
                seen: Some(as_the_screen_showed(&from_byte_per_char(&text))),
                next: Some("move the wound to an earlier call".to_string()),
            });
        }
        if Instant::now() > budget {
            let _ = session.process_mut().kill(Signal::SIGKILL);
            // A call that froze between the last look and this one is
            // standing there still. The shim is niwa's grandchild and
            // outlives the run, and a failed scenario keeps its
            // machine, so letting it go here is what keeps a frozen
            // shim out of the snapshot a person reads. It is best
            // effort. The wound that never fired is the failure this
            // returns.
            let _ = std::fs::write(control.join(crate::inventory::WOUND_RELEASED), "");
            return Err(Trouble {
                origin: Origin::Machine,
                happened: format!(
                    "the wound never fired, and the run was killed at its {} second deadline",
                    deadline.as_secs()
                ),
                expected: "a wound a scenario declares freezes one call".to_string(),
                seen: None,
                next: Some("move the wound to an earlier call".to_string()),
            });
        }
        std::thread::sleep(Duration::from_millis(STATUS_POLL_MS));
    }

    let killed = |happened: String| Trouble {
        origin: Origin::Machine,
        happened,
        expected: "the run is killed while one of its calls stands frozen".to_string(),
        seen: None,
        next: None,
    };
    // The kill reaps the run before it comes back, which is the order
    // the wound needs: a run that could still see the call it was
    // frozen on end is the race this whole mechanism is against.
    session
        .process_mut()
        .kill(Signal::SIGKILL)
        .map_err(|error| killed(format!("the run did not take the signal: {error}")))?;
    std::fs::write(control.join(crate::inventory::WOUND_RELEASED), "")
        .map_err(|error| killed(format!("the frozen call was not let go: {error}")))?;
    let tail = session.exp_eof().unwrap_or_default();
    Ok(as_the_screen_showed(&from_byte_per_char(&tail)))
}

/// Run the command with no terminal at all, and hand back everything
/// it wrote.
///
/// A command the scenario runs by its own hand takes this path, and so
/// does a verb that reads its input rather than a prompt: sealing a
/// secret takes the value on stdin, because an argument would put it
/// in the process list.
///
/// A thread of its own reads each of the two pipes and writes the
/// input, so a command that fills one while the runner waits on
/// another cannot stall. What comes back is stdout and then stderr,
/// because two pipes read at once carry no order between them.
pub fn piped(
    command: Command,
    input: Option<&str>,
    deadline: Duration,
) -> Result<Transcript, Trouble> {
    drained(command, input, deadline, false)
}

/// The same, for a command that leads a process group of its own: a
/// hand step's shell, and the piped installer once its detach has made
/// it the leader of a new session.
///
/// Every process in the group holds the same two pipes. So the command
/// is done once it has exited and both pipes have closed, and at the
/// deadline the whole group is killed. A kill of the leader alone
/// leaves its children holding the pipes, and the step waits on them
/// past any deadline. A child that leads no group has none, and the
/// kill finds nothing.
pub fn grouped(command: Command, deadline: Duration) -> Result<Transcript, Trouble> {
    drained(command, None, deadline, true)
}

fn drained(
    mut command: Command,
    input: Option<&str>,
    deadline: Duration,
    group: bool,
) -> Result<Transcript, Trouble> {
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            Trouble::plain(
                format!("the command did not start: {error}"),
                "the step runs a command on the machine".to_string(),
            )
        })?;
    // The handle is dropped once the input is written, which is the
    // end of file a verb reading to the end waits for.
    let fed = child.stdin.take().zip(input.map(ToString::to_string)).map(
        |(mut pipe, held)| -> std::thread::JoinHandle<()> {
            std::thread::spawn(move || {
                let _ = pipe.write_all(held.as_bytes());
            })
        },
    );
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let budget = Instant::now() + deadline;
    let ended = loop {
        let open = group
            && [&out, &err]
                .into_iter()
                .flatten()
                .any(|held| !held.is_finished());
        match child.try_wait() {
            Ok(Some(status)) if !open => break Ok(status.code().unwrap_or(-1)),
            Err(error) => break Err(format!("the exit status did not come back: {error}")),
            _ if Instant::now() > budget => {
                if group {
                    fell(child.id());
                }
                let _ = child.kill();
                let _ = child.wait();
                break Err(format!(
                    "the command ran past its {} second deadline and was killed",
                    deadline.as_secs()
                ));
            }
            _ => std::thread::sleep(Duration::from_millis(STATUS_POLL_MS)),
        }
    };
    if let Some(fed) = fed {
        let _ = fed.join();
    }
    let mut text = out.map_or_else(String::new, |held| held.join().unwrap_or_default());
    if let Some(held) = err {
        text.push_str(&held.join().unwrap_or_default());
    }
    match ended {
        Ok(code) => Ok(Transcript { text, code }),
        Err(happened) => Err(Trouble {
            origin: Origin::Machine,
            happened,
            expected: "the command ends on its own inside the deadline".to_string(),
            seen: Some(text),
            next: None,
        }),
    }
}

/// How long `/bin/kill` may take. It answers at once, so five seconds
/// is far past it and short of any step's own deadline.
const FELLING: Duration = Duration::from_secs(5);

/// Kill every process in the group `leader` leads.
///
/// std kills one process, and the runner holds no unsafe code, so
/// `/bin/kill` kills the group, under a deadline of its own. A group
/// stands while any process in it does, even after its leader has
/// exited, and its id goes to no other process while it stands.
fn fell(leader: u32) {
    let mut kill = Command::new("/bin/kill");
    kill.args(["-KILL", "--", &format!("-{leader}")]);
    let _ = piped(kill, None, FELLING);
}

/// One pipe, read to its end on a thread of its own. Bytes that are
/// not UTF-8 are shown lossily: a transcript is read, never re-run.
fn drain(
    pipe: Option<impl std::io::Read + Send + 'static>,
) -> Option<std::thread::JoinHandle<String>> {
    let mut pipe = pipe?;
    Some(std::thread::spawn(move || {
        let mut held = Vec::new();
        let _ = pipe.read_to_end(&mut held);
        String::from_utf8_lossy(&held).into_owned()
    }))
}

/// The budget, checked either side of a wait. A command still running
/// past it is killed here, because nothing else in the conversation
/// will stop it.
fn overrun(
    session: &mut PtySession,
    budget: Instant,
    deadline: Duration,
    text: &str,
) -> Option<Trouble> {
    if Instant::now() <= budget {
        return None;
    }
    let _ = session.process_mut().kill(Signal::SIGKILL);
    Some(Trouble {
        origin: Origin::Machine,
        happened: format!(
            "the command ran past its {} second deadline and was killed",
            deadline.as_secs()
        ),
        expected: "the whole step finishes inside that deadline".to_string(),
        seen: Some(as_the_screen_showed(text)),
        next: None,
    })
}

/// The exit status, polled rather than waited on.
///
/// The end of output is not the end of the command: a grandchild can
/// hold the terminal open, and a command can close its own output and
/// keep running. A blocking wait on either has no bound, so the poll
/// carries the budget the rest of the conversation carries.
fn reap(
    session: &mut PtySession,
    budget: Instant,
    deadline: Duration,
    text: &str,
) -> Result<WaitStatus, Trouble> {
    loop {
        match session.process().status() {
            Some(WaitStatus::StillAlive) => {}
            Some(status) => return Ok(status),
            None => {
                return Err(Trouble {
                    origin: Origin::Machine,
                    happened: "the exit status did not come back".to_string(),
                    expected: "every command reports how it ended".to_string(),
                    seen: Some(as_the_screen_showed(text)),
                    next: None,
                });
            }
        }
        if let Some(overrun) = overrun(session, budget, deadline, text) {
            return Err(overrun);
        }
        std::thread::sleep(Duration::from_millis(STATUS_POLL_MS));
    }
}

/// A prompt that never came. rexpect hands back what it did read, and
/// that tail is the most useful thing a report can carry.
fn unanswered(wanted: &str, error: &Error, text: &str) -> Trouble {
    let mut seen = text.to_string();
    let happened = match error {
        Error::Timeout { got, timeout, .. } => {
            seen.push_str(&from_byte_per_char(got));
            format!(
                "the terminal never showed \"{wanted}\" in {} seconds",
                timeout.as_secs()
            )
        }
        Error::EOF { got, .. } => {
            seen.push_str(&from_byte_per_char(got));
            format!("the command ended before the terminal showed \"{wanted}\"")
        }
        other => format!("waiting for \"{wanted}\": {other}"),
    };
    Trouble {
        origin: Origin::Machine,
        happened,
        expected: "the scenario waits for that text, then answers it".to_string(),
        seen: Some(as_the_screen_showed(&seen)),
        next: None,
    }
}

/// The pty reader keeps one character per byte it read, so a `·`
/// arrives as the two characters of its encoding. A needle is bent
/// the same way, or it never matches.
fn byte_per_char(text: &str) -> String {
    text.bytes().map(char::from).collect()
}

/// The reverse, for a transcript a person reads. Every needle is a
/// whole string, so no piece of transcript starts inside a character.
fn from_byte_per_char(read: &str) -> String {
    let bytes: Vec<u8> = read
        .chars()
        .map(|held| u8::try_from(held as u32).unwrap_or(b'?'))
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// What the screen showed, from what the pty carried.
///
/// The progress line redraws itself by returning to column zero and
/// erasing to the end of the line, so on any line only the text after
/// the last carriage return ever stood on the screen. Collapsing it
/// here also drops the elapsed seconds the progress line carries,
/// which is what keeps a transcript free of the clock. The escape
/// codes are already gone: the reader strips them.
fn as_the_screen_showed(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .split('\n')
        .map(|line| line.rsplit_once('\r').map_or(line, |(_, last)| last))
        .collect::<Vec<&str>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// Three waits of four hundred milliseconds each sit inside an
    /// eight hundred millisecond per-wait timeout and outside an
    /// eight hundred millisecond budget. Only the budget stops this,
    /// and the last command holds the terminal open after its parent
    /// dies, which is the case a blocking wait never returns from.
    #[test]
    fn the_budget_stops_a_command_no_single_wait_would() {
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("echo a; sleep 0.4; echo b; sleep 0.4; echo c; sleep 0.4; echo d; sleep 5");
        let turns: Vec<Turn> = ["a", "b", "c", "d"]
            .iter()
            .map(|wanted| Turn::Expect((*wanted).to_string()))
            .collect();

        let started = Instant::now();
        let trouble = converse(command, &turns, Duration::from_millis(800))
            .err()
            .unwrap();

        assert!(
            trouble.happened.contains("was killed"),
            "{}",
            trouble.happened
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "the command outlived its budget by {:?}",
            started.elapsed()
        );
    }

    /// A piped run carries both streams and the exit code, and no
    /// terminal is opened for it.
    #[test]
    fn a_piped_command_hands_back_both_streams_and_its_code() {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("echo out; echo err >&2; exit 3");
        let transcript = piped(command, None, Duration::from_secs(5)).ok().unwrap();
        assert_eq!(transcript.code, 3);
        assert_eq!(transcript.text, "out\nerr\n");
    }

    /// More than a pipe holds, written while the runner is waiting on
    /// the other pipe. Without a reader of its own this deadlocks.
    #[test]
    fn a_command_that_fills_a_pipe_does_not_wedge() {
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("i=0; while [ $i -lt 4000 ]; do echo 0123456789; i=$((i+1)); done");
        let transcript = piped(command, None, Duration::from_secs(20)).ok().unwrap();
        assert_eq!(transcript.code, 0);
        assert_eq!(transcript.text.lines().count(), 4000);
    }

    /// A verb that seals a secret reads the value to the end of its
    /// input, so the handle has to close once the value is written.
    #[test]
    fn a_piped_command_reads_what_the_scenario_hands_it() {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("cat");
        let transcript = piped(command, Some("hunter2\n"), Duration::from_secs(5))
            .ok()
            .unwrap();
        assert_eq!(transcript.code, 0);
        assert_eq!(transcript.text, "hunter2\n");
    }

    /// A stand-in for the shim: a child of the run that says it is
    /// standing at the wound, waits to be let go, and leaves a mark
    /// once it has been. It ignores the hangup that follows the run's
    /// death, so what ends it is the release and nothing else.
    fn frozen(control: &Path) -> Command {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(format!(
            "( trap '' HUP; : >{0}/wound-ready; \
               while [ ! -f {0}/wound-released ]; do sleep 0.02; done; \
               : >{0}/let-go ) & wait",
            control.display()
        ));
        command
    }

    /// A path that turns up inside the wait, or does not.
    fn arrives(path: &Path) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if path.exists() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// The whole mechanism: the run is killed at the place the
    /// machine named, and the call it was frozen on is let go
    /// afterwards rather than left standing.
    ///
    /// macOS revokes the terminal when the run that owned it dies, so
    /// the run's own end of the machine closes before the frozen
    /// child does. The mark is waited for rather than assumed.
    #[test]
    fn a_frozen_call_is_let_go_and_the_run_is_killed() {
        let control = tempfile::tempdir().unwrap();
        let started = Instant::now();
        wounded(
            frozen(control.path()),
            Duration::from_secs(10),
            control.path(),
        )
        .ok()
        .unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the run outlived its wound by {:?}",
            started.elapsed()
        );
        assert!(control.path().join("wound-released").exists());
        assert!(arrives(&control.path().join("let-go")));
    }

    /// A run that ended on its own never reached the call the wound
    /// names, so the scenario proved nothing it meant to.
    #[test]
    fn a_run_that_finished_before_the_wound_is_a_failure() {
        let control = tempfile::tempdir().unwrap();
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("echo done");
        let trouble = wounded(command, Duration::from_secs(10), control.path())
            .err()
            .unwrap();
        assert_eq!(trouble.happened, "the run finished before the wound");
    }

    /// A run the deadline killed is a failure, and the release still
    /// goes out. A call that froze on the last look would otherwise
    /// stand in the kept machine until its own bound ran out.
    #[test]
    fn a_wound_that_never_fired_is_a_failure() {
        let control = tempfile::tempdir().unwrap();
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("sleep 30");
        let trouble = wounded(command, Duration::from_millis(300), control.path())
            .err()
            .unwrap();
        assert!(
            trouble.happened.contains("the wound never fired"),
            "{}",
            trouble.happened
        );
        assert!(control.path().join("wound-released").exists());
    }

    #[test]
    fn a_piped_command_past_its_deadline_is_killed() {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("sleep 30");
        let trouble = piped(command, None, Duration::from_millis(300))
            .err()
            .unwrap();
        assert!(
            trouble.happened.contains("was killed"),
            "{}",
            trouble.happened
        );
    }
}
