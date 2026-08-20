//! One command on a pseudo-terminal: spawn it, take its turns, and
//! read the exit status, all inside one deadline.

use std::process::Command;
use std::time::{Duration, Instant};

use rexpect::error::Error;
use rexpect::process::{Signal, WaitStatus};
use rexpect::session::{Options, PtySession, spawn_with_options};

use crate::report::Trouble;
use crate::scenario::Turn;

/// What the terminal showed, and what the command exited with.
pub struct Transcript {
    pub text: String,
    pub code: i32,
}

/// A child that ignores the first signal is force-killed two seconds
/// later: long enough for an orderly exit, short enough that one
/// stuck command does not hold the whole scenario.
const KILL_GRACE_MS: u64 = 2_000;

/// How often the runner asks a finished command for its exit status.
/// Twenty milliseconds is under the time a person notices and far
/// above the cost of one waitpid.
const STATUS_POLL_MS: u64 = 20;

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
            Turn::Send(keys) => {
                session.send_line(keys).map_err(|error| Trouble {
                    happened: format!("the answer \"{keys}\" did not reach the terminal: {error}"),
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
            happened: format!("the command was killed by {signal}"),
            expected: "the command exits on its own".to_string(),
            seen: Some(as_the_screen_showed(&text)),
            next: None,
        }),
        other => Err(Trouble {
            happened: format!("the command ended as {other:?}"),
            expected: "the command exits on its own".to_string(),
            seen: Some(as_the_screen_showed(&text)),
            next: None,
        }),
    }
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
}
