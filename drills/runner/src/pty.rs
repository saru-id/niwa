//! One command on a pseudo-terminal: spawn it, take its turns, and
//! read the exit status, all inside one deadline.

use std::process::Command;
use std::time::{Duration, Instant};

use rexpect::error::Error;
use rexpect::process::{Signal, WaitStatus};
use rexpect::session::{Options, spawn_with_options};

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

/// Run the command, answering the prompts the turns name. The
/// deadline is enforced twice: once per wait by the pty reader, and
/// once for the whole conversation here, so a command that answers
/// every prompt slowly still has a bound.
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
                })?;
                text.push_str(keys);
                text.push('\n');
            }
        }
        if Instant::now() > budget {
            let _ = session.process_mut().kill(Signal::SIGKILL);
            return Err(Trouble {
                happened: format!(
                    "the command ran past its {} second deadline and was killed",
                    deadline.as_secs()
                ),
                expected: "the whole step finishes inside that deadline".to_string(),
                seen: Some(as_the_screen_showed(&text)),
            });
        }
    }

    let tail = session.exp_eof().map_err(|error| Trouble {
        happened: format!("the command never finished: {error}"),
        expected: "the command ends on its own once its prompts are answered".to_string(),
        seen: Some(as_the_screen_showed(&text)),
    })?;
    text.push_str(&from_byte_per_char(&tail));
    let status = session.process().wait().map_err(|error| {
        Trouble::plain(
            format!("the exit status did not come back: {error}"),
            "every command reports how it ended".to_string(),
        )
    })?;
    match status {
        WaitStatus::Exited(_, code) => Ok(Transcript {
            text: as_the_screen_showed(&text),
            code,
        }),
        WaitStatus::Signaled(_, signal, _) => Err(Trouble {
            happened: format!("the command was killed by {signal}"),
            expected: "the command exits on its own".to_string(),
            seen: Some(as_the_screen_showed(&text)),
        }),
        other => Err(Trouble {
            happened: format!("the command ended as {other:?}"),
            expected: "the command exits on its own".to_string(),
            seen: Some(as_the_screen_showed(&text)),
        }),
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
