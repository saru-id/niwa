//! The installer as a stream: `curl | sh` runs what has arrived, so a
//! connection that drops must leave a script that runs nothing.

#![allow(
    clippy::unwrap_used,
    reason = "this is a test crate; tests panic loudly by design"
)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// What `/bin/sh` does with the text it is fed: its exit status.
///
/// PATH names one empty directory, so no program can run, and an unset
/// PATH would fall back to the shell's own default and find real ones.
/// A shell that reaches a command it cannot find gives status 127, the
/// status POSIX fixes for that, and the installer's `set -e` makes that
/// its exit. So 127 says the text ran a command. The deadline is perl's
/// alarm, as in every other suite: 10 seconds is far past what a shell
/// takes to parse 5 KB and stop.
fn fed(text: &[u8], home: &Path, empty: &Path) -> i32 {
    let mut shell = Command::new("/usr/bin/perl")
        .args([
            "-e",
            "alarm shift; exec @ARGV or die \"exec: $!\"",
            "--",
            "10",
            "/bin/sh",
        ])
        .env_clear()
        .env("HOME", home)
        .env("PATH", empty)
        .current_dir(empty)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    shell.stdin.take().unwrap().write_all(text).unwrap();
    shell.wait().unwrap().code().unwrap_or(-1)
}

/// Every cut ends a line, and one more falls at byte 500, mid-line.
/// The shell decides whether a command is whole at the end of a line,
/// and inside the function a cut anywhere leaves it unclosed, so the
/// shell refuses it. The last line is the exception this does not
/// cover: cut after the four bytes `main`, it is a whole command, and
/// the installer runs with no arguments.
#[test]
fn a_cut_off_installer_runs_nothing() {
    let script = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh")).unwrap();
    let ground = tempfile::tempdir().unwrap();
    let home = ground.path().join("home");
    let empty = ground.path().join("empty");
    std::fs::create_dir(&home).unwrap();
    std::fs::create_dir(&empty).unwrap();

    let mut cuts: Vec<usize> = script
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'\n')
        .map(|(at, _)| at + 1)
        .collect();
    cuts.insert(0, 0);
    cuts.push(500);
    let whole = script.len();
    cuts.retain(|cut| *cut < whole);

    for cut in cuts {
        let code = fed(&script[..cut], &home, &empty);
        assert_ne!(code, 127, "the first {cut} bytes ran a command");
        let landed: Vec<_> = std::fs::read_dir(&home).unwrap().collect();
        assert!(
            landed.is_empty(),
            "the first {cut} bytes left something in the home"
        );
    }

    // The detector sees a run: the whole script reaches its first
    // command and stops there.
    assert_eq!(fed(&script, &home, &empty), 127);
}
