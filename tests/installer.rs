//! The installer as a stream: `curl | sh` runs what has arrived, so a
//! connection that drops must leave a script that runs nothing. A few
//! cuts do run something, and `BOUNDARY` names each one.

#![allow(
    clippy::unwrap_used,
    reason = "this is a test crate; tests panic loudly by design"
)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Every cut of `install.sh` that runs a command, and nothing else.
///
/// A cut is named by the whole line it falls in and how many bytes of
/// that line arrived. The third field is the first command the shell's
/// trace shows, and the fourth is what that cut does on a person's
/// machine. Every other cut the test makes runs nothing but the
/// script's own `set -eu`.
///
/// A change to `install.sh` that closes or widens this boundary turns
/// the test red. Then this list is updated to what the script now does,
/// and the note on rows C01-04 and C13-03 of the claims matrix with it.
const BOUNDARY: [(&str, usize, &str, &str); 16] = [
    ("set -eu", 1, "+ s", "tries a program named `s`"),
    ("set -eu", 2, "+ se", "tries a program named `se`"),
    (
        "set -eu",
        3,
        "+ set",
        "runs `set` with no arguments, which prints every shell variable",
    ),
    ("set -eu", 4, "+ set", "the same as the cut before it"),
    (
        "set -eu",
        5,
        "+ set -",
        "runs `set -`, and the stream ends there",
    ),
    (
        "set -eu",
        6,
        "+ set -e",
        "runs `set -e`, and the stream ends there",
    ),
    ("main() {", 1, "+ m", "tries a program named `m`"),
    ("main() {", 2, "+ ma", "tries a program named `ma`"),
    ("main() {", 3, "+ mai", "tries a program named `mai`"),
    (
        "main() {",
        4,
        "+ main",
        "tries a program named `main`, which the script has not yet defined",
    ),
    ("main \"$@\"", 1, "+ m", "tries a program named `m`"),
    ("main \"$@\"", 2, "+ ma", "tries a program named `ma`"),
    ("main \"$@\"", 3, "+ mai", "tries a program named `mai`"),
    (
        "main \"$@\"",
        4,
        "+ main",
        "runs the whole installer with no arguments, so an install given \
         --config installs without the config",
    ),
    ("main \"$@\"", 5, "+ main", "the same as the cut before it"),
    (
        "main \"$@\"",
        9,
        "+ main",
        "runs the whole installer with its arguments: only the newline is lost",
    ),
];

/// The script's first command, which every cut past its line runs. It
/// sets options and runs nothing.
const OWN: &str = "+ set -eu";

/// What `/bin/sh -x` showed of the text it was fed, and what it left.
///
/// The first list holds each command the shell ran or tried, one trace
/// line each, without the script's own `set -eu`. PATH names one empty
/// directory, so no program can run, and an unset PATH would fall back
/// to the shell's own default and find real ones. A builtin or a
/// function runs all the same, and the trace shows it. The second list
/// is every path the run left anywhere under `ground`, which holds the
/// home and the empty directory and nothing else.
///
/// The deadline is perl's alarm, as in every other suite: 10 seconds is
/// far past what a shell takes to parse 5 KB and stop.
fn fed(text: &[u8], ground: &Path) -> (Vec<String>, Vec<String>) {
    let home = ground.join("home");
    let empty = ground.join("empty");
    let mut shell = Command::new("/usr/bin/perl")
        .args([
            "-e",
            "alarm shift; exec @ARGV or die \"exec: $!\"",
            "--",
            "10",
            "/bin/sh",
            "-x",
        ])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", &empty)
        .current_dir(&empty)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A shell that stops early closes its end before the rest arrives.
    let _ = shell.stdin.take().unwrap().write_all(text);
    let shown = shell.wait_with_output().unwrap();
    let ran = String::from_utf8_lossy(&shown.stderr)
        .lines()
        .filter(|line| line.starts_with('+') && *line != OWN)
        .map(ToString::to_string)
        .collect();
    let mut landed: Vec<String> = [ground, &home, &empty]
        .into_iter()
        .flat_map(|dir| std::fs::read_dir(dir).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| *path != home && *path != empty)
        .map(|path| path.display().to_string())
        .collect();
    landed.sort();
    (ran, landed)
}

/// Every cut the test makes: every line boundary, and every byte of
/// every line that stands outside a function body. Inside a body the
/// function is unclosed wherever the stream stops, so the shell refuses
/// the whole text there, and one cut per line is enough to show it.
///
/// Each cut is the byte count it keeps, the line it falls in, and how
/// many bytes of that line arrived.
fn cuts(script: &[u8]) -> Vec<(usize, String, usize)> {
    let mut cuts = Vec::new();
    let mut start = 0;
    let mut inside = false;
    for line in script.split_inclusive(|byte| *byte == b'\n') {
        let text = String::from_utf8_lossy(line.strip_suffix(b"\n").unwrap_or(line)).into_owned();
        let opens = !inside && text.ends_with("() {");
        let closes = inside && text == "}";
        let kept = if inside && !closes { 0 } else { text.len() };
        for arrived in 0..=kept {
            cuts.push((start + arrived, text.clone(), arrived));
        }
        inside = (inside || opens) && !closes;
        start += line.len();
    }
    cuts.retain(|(cut, _, _)| *cut < script.len());
    cuts
}

/// Feed every cut of the script to the shell, and say what disagrees
/// with `BOUNDARY`: a cut that ran something unnamed, a named cut that
/// ran nothing or something else, or a cut that left a file anywhere in
/// the test's own directories.
///
/// About nine hundred cuts are fed, so they are spread over a few
/// threads, each with directories of its own, and judged in order once
/// all are back.
fn boundary_of(script: &[u8]) -> Result<(), String> {
    let cuts = cuts(script);
    let workers = std::thread::available_parallelism().map_or(4, |count| count.get().min(8));
    let mut seen = vec![(Vec::new(), Vec::new()); cuts.len()];
    std::thread::scope(|scope| {
        let spread: Vec<_> = (0..workers)
            .map(|worker| {
                let cuts = &cuts;
                scope.spawn(move || {
                    let ground = tempfile::tempdir().unwrap();
                    std::fs::create_dir(ground.path().join("home")).unwrap();
                    std::fs::create_dir(ground.path().join("empty")).unwrap();
                    cuts.iter()
                        .enumerate()
                        .skip(worker)
                        .step_by(workers)
                        .map(|(at, (cut, _, _))| (at, fed(&script[..*cut], ground.path())))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for worker in spread {
            for (at, shown) in worker.join().unwrap() {
                seen[at] = shown;
            }
        }
    });
    let update = "update BOUNDARY in tests/installer.rs to what the script now does, \
                  and the note on rows C01-04 and C13-03 of the claims matrix with it";
    let mut named: Vec<(&str, usize, &str)> = BOUNDARY
        .iter()
        .map(|(line, arrived, first, _)| (*line, *arrived, *first))
        .collect();
    for ((cut, line, arrived), (ran, landed)) in cuts.iter().zip(&seen) {
        if !landed.is_empty() {
            return Err(format!(
                "the first {cut} bytes, {arrived} of `{line}`, left {landed:?}"
            ));
        }
        let at = named
            .iter()
            .position(|(held, count, _)| held == line && count == arrived);
        match (ran.first(), at) {
            (None, None) => {}
            (Some(first), Some(at)) if first == named[at].2 => {
                named.remove(at);
            }
            (first, _) => {
                return Err(format!(
                    "the first {cut} bytes, {arrived} of `{line}`, ran {:?} where BOUNDARY \
                     says {:?}; {update}",
                    first,
                    at.map(|at| named[at].2)
                ));
            }
        }
    }
    if !named.is_empty() {
        return Err(format!("no cut ran {named:?}; {update}"));
    }
    Ok(())
}

fn installer() -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh")).unwrap()
}

#[test]
fn a_cut_off_installer_runs_only_its_named_boundary() {
    boundary_of(&installer()).unwrap();
}

/// A builtin runs with no PATH at all, and a redirection writes. A
/// top-level line that writes beside the home is seen, both as a cut
/// that ran something unnamed and as a file left behind.
#[test]
fn a_top_level_builtin_is_seen() {
    let script = String::from_utf8(installer()).unwrap();
    let written = script.replacen("set -eu\n", "set -eu\n: >\"$HOME/../escaped\"\n", 1);
    assert_ne!(written, script);
    let said = boundary_of(written.as_bytes()).unwrap_err();
    assert!(said.contains("escaped"), "{said}");
}

/// The call at the top runs before the function it names is whole, so
/// every cut after it tries to run the installer.
#[test]
fn a_call_moved_to_the_top_is_seen() {
    let script = String::from_utf8(installer()).unwrap();
    let moved = script.replacen("\nmain \"$@\"\n", "\n", 1).replacen(
        "set -eu\n",
        "set -eu\nmain \"$@\"\n",
        1,
    );
    assert_ne!(moved, script);
    let said = boundary_of(moved.as_bytes()).unwrap_err();
    assert!(said.contains("ran Some(\"+ main\")"), "{said}");
}
