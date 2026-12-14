//! The installer as a stream: `curl | sh` runs what has arrived, so a
//! connection that drops must leave a script that runs nothing.

#![allow(
    clippy::unwrap_used,
    reason = "this is a test crate; tests panic loudly by design"
)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// What `/bin/sh -x` showed of the text it was fed, and what it left.
///
/// The first list holds each command the shell ran or tried, one trace
/// line each. PATH names one empty directory, so no program can run,
/// and an unset PATH would fall back to the shell's own default and
/// find real ones. A builtin or a function runs all the same, and the
/// trace shows it. The second list is every path the run left anywhere
/// under `ground`, which holds the home and the empty directory and
/// nothing else.
///
/// The deadline is perl's alarm, as in every other suite: 10 seconds is
/// far past what a shell takes to parse 6 KB and stop.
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
        .filter(|line| line.starts_with('+'))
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

/// Where a cut falls, for a person reading a failure: the line it
/// falls in and how many bytes of that line arrived.
fn place(script: &[u8], cut: usize) -> (String, usize) {
    let start = script[..cut]
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |at| at + 1);
    let end = script[start..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(script.len(), |at| start + at);
    (
        String::from_utf8_lossy(&script[start..end]).into_owned(),
        cut - start,
    )
}

/// Feed the shell every prefix of the script that stops before its
/// last byte, and say what the first one that ran or left anything
/// did. The script must end in a newline. The one prefix left out is
/// the script without that newline, and a shell needs no newline to
/// end the last command, so it reads that prefix as the whole script.
///
/// That is one shell for each byte, about 5,500 of them, spread over up
/// to eight threads, each with directories of its own. The claim is
/// about every byte, so a script that runs nothing is cut at every byte
/// rather than at a sample of them. The cuts go in blocks of 256, in
/// order, and the pass stops after the first block that holds a cut
/// that ran. A script that runs something early stops there: the
/// tests that change the installer to see a red show it within the
/// first three blocks. A block is 32 cuts for each of eight threads,
/// enough that waiting for the slowest thread at the end of a block
/// costs little. On an Apple M4 with ten cores the whole pass takes 5.9
/// to 6.7 seconds, and three blocks take under one.
fn runs_nothing_cut_short(script: &[u8]) -> Result<(), String> {
    if !script.ends_with(b"\n") {
        return Err("the script does not end in a newline".to_string());
    }
    let cuts: Vec<usize> = (0..script.len() - 1).collect();
    let workers = std::thread::available_parallelism().map_or(4, |count| count.get().min(8));
    for block in cuts.chunks(256) {
        let mut seen = vec![(Vec::new(), Vec::new()); block.len()];
        std::thread::scope(|scope| {
            let spread: Vec<_> = (0..workers)
                .map(|worker| {
                    scope.spawn(move || {
                        let ground = tempfile::tempdir().unwrap();
                        std::fs::create_dir(ground.path().join("home")).unwrap();
                        std::fs::create_dir(ground.path().join("empty")).unwrap();
                        block
                            .iter()
                            .enumerate()
                            .skip(worker)
                            .step_by(workers)
                            .map(|(at, cut)| (at, fed(&script[..*cut], ground.path())))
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
        for (cut, (ran, landed)) in block.iter().zip(&seen) {
            if ran.is_empty() && landed.is_empty() {
                continue;
            }
            let (line, arrived) = place(script, *cut);
            return Err(format!(
                "the first {cut} bytes, {arrived} of `{line}`, ran {ran:?} and left {landed:?}"
            ));
        }
    }
    Ok(())
}

fn installer() -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh")).unwrap()
}

#[test]
fn a_cut_off_installer_runs_nothing() {
    runs_nothing_cut_short(&installer()).unwrap();
}

/// The harness sees a script that runs: the installer whole, and the
/// one prefix the test leaves out, both reach `main`.
#[test]
fn the_whole_installer_is_seen_to_run() {
    let script = installer();
    let ground = tempfile::tempdir().unwrap();
    std::fs::create_dir(ground.path().join("home")).unwrap();
    std::fs::create_dir(ground.path().join("empty")).unwrap();
    for text in [&script[..], &script[..script.len() - 1]] {
        let (ran, _) = fed(text, ground.path());
        assert!(ran.iter().any(|line| line == "+ main"), "{ran:?}");
    }
}

/// A builtin runs with no PATH at all, and a redirection writes. A line
/// above the group runs as soon as it arrives, and the test sees it.
/// The line goes above the brace that opens the group, or above
/// `set -eu` in an installer that has lost the brace, so the test
/// answers for its own claim whatever else is wrong with the group.
#[test]
fn a_line_above_the_group_is_seen() {
    let mut written = String::from_utf8(installer()).unwrap();
    let at = written
        .find("\n{\nset -eu\n")
        .or_else(|| written.find("\nset -eu\n"))
        .map_or(0, |at| at + 1);
    written.insert_str(at, ": >\"$HOME/../escaped\"\n");
    let said = runs_nothing_cut_short(written.as_bytes()).unwrap_err();
    assert!(said.contains("escaped"), "{said}");
}

/// Without the group, each line runs as it arrives: a cut inside the
/// word `set` tries a program named `s`.
#[test]
fn an_installer_without_its_group_is_seen() {
    let script = String::from_utf8(installer()).unwrap();
    let opened = script.replacen("\n{\nset -eu\n", "\n\nset -eu\n", 1);
    // An installer that has already lost its closing brace is bare at
    // that end as it stands.
    let bare = opened.strip_suffix("}\n").unwrap_or(&opened);
    assert_ne!(bare, script);
    let said = runs_nothing_cut_short(bare.as_bytes()).unwrap_err();
    assert!(said.contains("ran [\"+ s\"]"), "{said}");
}
