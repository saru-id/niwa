//! One command on a pseudo-terminal: spawn it, take its turns, and
//! read the exit status, all inside one deadline.

use std::process::Command;
use std::time::{Duration, Instant};

use rexpect::process::{Signal, WaitStatus};
use rexpect::session::{Options, spawn_with_options};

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
) -> Result<Transcript, String> {
    let budget = Instant::now() + deadline;
    let milliseconds = u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX);
    let mut session = spawn_with_options(
        command,
        Options::new()
            .timeout_ms(Some(milliseconds))
            .strip_ansi_escape_codes(true),
    )
    .map_err(|error| format!("the pty did not start: {error}"))?;
    session.process_mut().set_kill_timeout(Some(KILL_GRACE_MS));

    let mut text = String::new();
    for turn in turns {
        match turn {
            Turn::Expect(wanted) => {
                let before = session
                    .exp_string(&byte_per_char(wanted))
                    .map_err(|error| format!("waiting for \"{wanted}\": {error}"))?;
                text.push_str(&from_byte_per_char(&before));
                text.push_str(wanted);
            }
            // Every prompt reads a line, so the keys carry a newline.
            // The pty runs with its echo off, so the answer is written
            // into the transcript here: a person's own terminal shows
            // what they typed, and the screen this records is theirs.
            Turn::Send(keys) => {
                session
                    .send_line(keys)
                    .map_err(|error| format!("answering with \"{keys}\": {error}"))?;
                text.push_str(keys);
                text.push('\n');
            }
        }
        if Instant::now() > budget {
            let _ = session.process_mut().kill(Signal::SIGKILL);
            return Err(format!(
                "the command ran past its {} second deadline",
                deadline.as_secs()
            ));
        }
    }

    text.push_str(&from_byte_per_char(&session.exp_eof().map_err(
        |error| format!("waiting for the command to finish: {error}"),
    )?));
    let status = session
        .process()
        .wait()
        .map_err(|error| format!("reading the exit status: {error}"))?;
    match status {
        WaitStatus::Exited(_, code) => Ok(Transcript {
            text: as_the_screen_read(&text),
            code,
        }),
        WaitStatus::Signaled(_, signal, _) => Err(format!("the command was killed by {signal}")),
        other => Err(format!("the command ended as {other:?}")),
    }
}

/// The pty reader keeps one character per byte it read, so a `·`
/// arrives as the two characters of its encoding. A needle goes in
/// wearing the same shape, or it never matches.
fn byte_per_char(text: &str) -> String {
    text.bytes().map(char::from).collect()
}

/// The reverse: the bytes come back out of the characters that hold
/// them, and read as the text they were. A needle is whole, so no
/// piece of transcript ever starts inside a character.
fn from_byte_per_char(read: &str) -> String {
    let bytes: Vec<u8> = read
        .chars()
        .map(|held| u8::try_from(held as u32).unwrap_or(b'?'))
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// What a person would have seen, from what the pty carried.
///
/// The progress line redraws itself by returning to column zero and
/// erasing to the end of the line, so on any line only the text after
/// the last carriage return ever stood on the screen. Collapsing it
/// here also drops the elapsed seconds the progress line carries,
/// which is what keeps a transcript free of the clock. The escape
/// codes are already gone: the reader strips them.
fn as_the_screen_read(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .split('\n')
        .map(|line| line.rsplit_once('\r').map_or(line, |(_, last)| last))
        .collect::<Vec<&str>>()
        .join("\n")
}
