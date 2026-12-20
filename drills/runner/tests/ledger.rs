//! The ordered call ledger: whose call each line is, and what the
//! file survives.
//!
//! niwa prefetches in parallel, so several shims can be appending to
//! one machine's ledger in the same moment. Every `expect.calls`
//! query reads that file as the record of what happened, and a line
//! lost or cut in half would be answered as a call that never came.
//!
//! The order the lines land in is the order the calls were made,
//! which C11-01 makes program order. What this proves is the file:
//! sixteen shims at once, sixteen whole lines. They are held at a
//! gate the parent opens once every one of them is running, so the
//! appends overlap.
//!
//! It runs as an integration test because the shim is a real binary
//! it has to spawn, and cargo builds and names a binary for an
//! integration test and not for a unit test inside one.

#![allow(clippy::expect_used, reason = "tests panic loudly by design")]

use std::path::{Path, PathBuf};
use std::process::Command;

/// The shim's own on-disk interface, hand-written: one tool, one
/// invocation shape, one answer, and no way for a wounded world to
/// slow anything down. `drills/contracts/brew.luau` holds the entry
/// this mirrors.
const INVENTORY: &str = r#"{
  "tools": [
    {
      "name": "brew",
      "fixtures": {},
      "refusals": {},
      "knobs": [],
      "interior": false,
      "entries": [
        {
          "name": "outdated-quiet",
          "cite": "src/upstream.rs:outdated_counts",
          "argv": [{ "Literal": "outdated" }, { "Literal": "--quiet" }],
          "answer": {
            "Says": [
              {
                "when": "Otherwise",
                "respond": { "exit": 0, "stdout": "", "stderr": "" },
                "effect": []
              }
            ]
          }
        }
      ]
    }
  ],
  "behaviors": []
}"#;

/// How many shims write at once. niwa's prefetch runs one child per
/// resource it can read ahead, and a busy morning is a dozen or so;
/// sixteen is past that, enough to force the appends to overlap.
const AT_ONCE: usize = 16;

/// Every shim waits on this file before it runs, so the appends
/// overlap instead of following each other down the spawn loop. The
/// gate is checked every hundredth of a second, which is far shorter
/// than the spawns it is waiting for and far longer than a poll costs.
const GATE: &str = "start";

#[test]
fn a_ledger_many_shims_wrote_at_once_holds_every_line() {
    let machine = tempfile::tempdir().expect("a machine to write on");
    let root = machine.path();
    let control = root.join("drill");
    std::fs::create_dir_all(&control).expect("a control directory");
    std::fs::create_dir_all(root.join("home")).expect("a home");
    std::fs::create_dir_all(root.join("bin")).expect("a bin");
    std::fs::write(control.join("inventory.json"), INVENTORY).expect("an inventory");
    std::fs::write(control.join("step"), "1").expect("a step");
    let brew = root.join("bin/brew");
    std::os::unix::fs::symlink(Path::new(env!("CARGO_BIN_EXE_niwa-drill-shim")), &brew)
        .expect("brew linked to the shim");

    // A shell holds each shim at the gate and then becomes it, so no
    // shim can finish before the last one has started.
    let gate = root.join(GATE);
    let held = format!(
        "until [ -e '{}' ]; do sleep 0.01; done; exec '{}' outdated --quiet",
        gate.display(),
        brew.display()
    );
    let mut shims: Vec<std::process::Child> = (0..AT_ONCE)
        .map(|_| {
            Command::new("/bin/sh")
                .args(["-c", &held])
                .env_clear()
                .env("HOME", root.join("home"))
                .env("NIWA_DRILL_DIR", &control)
                // An instrumented shim writes its coverage profile
                // where this points, and the default is the working
                // directory the test runs in.
                .env("LLVM_PROFILE_FILE", root.join("%p-%m.profraw"))
                .spawn()
                .expect("a shim to run")
        })
        .collect();
    std::fs::write(&gate, "go").expect("the gate to open");
    for running in &mut shims {
        assert!(running.wait().expect("a shim to finish").success());
    }

    let ledger = read(&control.join("calls.log"));
    assert_eq!(ledger.len(), AT_ONCE, "the ledger lost a line");
    for line in &ledger {
        let call: serde_json::Value =
            serde_json::from_str(line).unwrap_or_else(|error| panic!("{line}: {error}"));
        assert_eq!(call["tool"], "brew");
        assert_eq!(call["argv"][0], "outdated");
        assert_eq!(call["argv"][1], "--quiet");
        assert_eq!(call["step"], 1);
        assert_eq!(call["truncated"], false);
    }
}

/// A scenario's own `sh` step runs with the hand marker in the control
/// directory, and every tool it reaches marks its line. The marker is a
/// file the runner owns, not a variable in the step's own environment:
/// without it the ledger would answer for two hands and `expect.calls`
/// could not tell them apart.
#[test]
fn a_call_the_scenarios_own_hand_made_says_so() {
    let machine = tempfile::tempdir().expect("a machine to write on");
    let root = machine.path();
    let control = root.join("drill");
    std::fs::create_dir_all(&control).expect("a control directory");
    std::fs::create_dir_all(root.join("home")).expect("a home");
    std::fs::create_dir_all(root.join("bin")).expect("a bin");
    std::fs::write(control.join("inventory.json"), INVENTORY).expect("an inventory");
    std::fs::write(control.join("step"), "1").expect("a step");
    let brew = root.join("bin/brew");
    std::os::unix::fs::symlink(Path::new(env!("CARGO_BIN_EXE_niwa-drill-shim")), &brew)
        .expect("brew linked to the shim");

    for hand in [false, true] {
        // The runner sets the marker before a hand step and clears it
        // before every other one. The shim reaches its control
        // directory through its own resolved path, so no environment
        // variable names it.
        std::fs::write(control.join("hand"), if hand { "1" } else { "" }).expect("the hand marker");
        let mut asked = Command::new(&brew);
        asked
            .args(["outdated", "--quiet"])
            .env_clear()
            .env("HOME", root.join("home"))
            .env("NIWA_DRILL_DIR", &control)
            .env("LLVM_PROFILE_FILE", root.join("%p-%m.profraw"));
        assert!(asked.status().expect("a shim to run").success());
    }

    let ledger = read(&control.join("calls.log"));
    assert_eq!(ledger.len(), 2);
    for (line, hand) in ledger.iter().zip([false, true]) {
        let call: serde_json::Value =
            serde_json::from_str(line).unwrap_or_else(|error| panic!("{line}: {error}"));
        assert_eq!(call["hand"], hand, "{line}");
    }
}

fn read(ledger: &PathBuf) -> Vec<String> {
    std::fs::read_to_string(ledger)
        .expect("a ledger the shims wrote")
        .lines()
        .map(ToString::to_string)
        .collect()
}
