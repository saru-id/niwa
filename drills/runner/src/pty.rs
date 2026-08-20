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
                    .exp_string(wanted)
                    .map_err(|error| format!("waiting for \"{wanted}\": {error}"))?;
                text.push_str(&before);
                text.push_str(wanted);
            }
            // Every prompt reads a line, so the keys carry a newline.
            Turn::Send(keys) => {
                session
                    .send_line(keys)
                    .map_err(|error| format!("answering with \"{keys}\": {error}"))?;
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

    text.push_str(
        &session
            .exp_eof()
            .map_err(|error| format!("waiting for the command to finish: {error}"))?,
    );
    let status = session
        .process()
        .wait()
        .map_err(|error| format!("reading the exit status: {error}"))?;
    match status {
        WaitStatus::Exited(_, code) => Ok(Transcript { text, code }),
        WaitStatus::Signaled(_, signal, _) => Err(format!("the command was killed by {signal}")),
        other => Err(format!("the command ended as {other:?}")),
    }
}
