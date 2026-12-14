//! A key a host file overrides, across the two passes of apply. Every
//! declaration of an overridden identity answers the config with the
//! result of the declaration the identity resolves to, in the plan
//! pass and in the execute pass. Everything runs the real binary in a
//! throwaway home, with stub `scutil`, `killall` and `brew` on PATH.

#![allow(
    clippy::unwrap_used,
    reason = "this is a test crate; tests panic loudly by design"
)]

mod common;
use common::{command, stderr, stdout, write};
use std::path::Path;
use std::process::Output;

const PRELUDE: &str = "local niwa = require(\"@niwa\")\n";

fn config(body: &str) -> String {
    format!("{PRELUDE}{body}")
}

/// A command that adds a line to `runs.log` each time it runs.
const RAN: &str = "'echo ran >>\"$HOME/runs.log\"'";

/// A home whose module and host file both declare things, with stub
/// tools on PATH: `scutil` names the machine `testbox` and logs each
/// call, `killall` logs what it was asked to restart, `brew` logs its
/// arguments and leaves a receipt for each name it installs, and
/// `count` logs each call. With `pending`, a run whose guard never
/// holds keeps every apply's execute pass going, and that pass meets
/// the module's declaration before the host file's.
fn overriding(module: &str, host: &str, pending: bool) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    let log = |name: &str| home.path().join(name).display().to_string();
    std::fs::create_dir_all(&bin).unwrap();
    for (tool, body) in [
        (
            "scutil",
            format!("echo \"$*\" >>'{}'\necho testbox", log("scutil.log")),
        ),
        ("killall", format!("echo \"$*\" >>'{}'", log("killall.log"))),
        (
            "brew",
            format!(
                "echo \"$*\" >>'{}'\nfor name in \"$@\"; do\n  test \"$name\" = install && continue\n  \
                 /bin/mkdir -p \"$HOMEBREW_PREFIX/Cellar/$name/1.0\" || exit 1\n  \
                 echo '{{}}' >\"$HOMEBREW_PREFIX/Cellar/$name/1.0/INSTALL_RECEIPT.json\" || exit 1\ndone",
                log("brew.log")
            ),
        ),
        ("count", format!("echo \"$*\" >>'{}'", log("count.log"))),
    ] {
        let path = bin.join(tool);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        std::fs::set_permissions(&path, permissions).unwrap();
    }
    write(home.path(), "modules/desktop.luau", &config(module));
    write(home.path(), "hosts/testbox.luau", &config(host));
    let run = if pending {
        format!("niwa.run({RAN}, {{ unless = false }})\n")
    } else {
        String::new()
    };
    write(
        home.path(),
        "init.luau",
        &config(&format!(
            "require(\"@self/modules/desktop\")\n{run}niwa.host()\n"
        )),
    );
    home
}

/// Run a verb in a home `overriding` built, with its stubs on PATH.
fn with_stubs(home: &Path, args: &[&str]) -> Output {
    command(home)
        .args(args)
        .env("PATH", home.join("bin"))
        .output()
        .unwrap()
}

fn applied(home: &Path) -> String {
    applied_with(home, &[])
}

fn applied_with(home: &Path, flags: &[&str]) -> String {
    let mut args = vec!["apply", "--yes", "--dirty"];
    args.extend(flags);
    let output = with_stubs(home, &args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}{}",
        stdout(&output),
        stderr(&output)
    );
    stdout(&output)
}

fn plan_exit(home: &Path) -> Option<i32> {
    with_stubs(home, &["plan"]).status.code()
}

/// How many journal steps wrote the Dock's autohide key.
fn autohide_writes(home: &Path) -> usize {
    let journal: serde_json::Value = serde_json::from_slice(
        &std::fs::read(home.join(".local/state/niwa/journal.json")).unwrap(),
    )
    .unwrap();
    journal["applies"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|apply| apply["steps"].as_array().unwrap())
        .filter(|step| step["identity"] == "defaults:com.apple.dock:autohide")
        .count()
}

fn autohide(home: &Path) -> Option<bool> {
    plist::Value::from_file(home.join("Library/Preferences/com.apple.dock.plist"))
        .ok()?
        .as_dictionary()?
        .get("autohide")?
        .as_boolean()
}

fn set_autohide(home: &Path, value: bool) {
    let dir = home.join("Library/Preferences");
    std::fs::create_dir_all(&dir).unwrap();
    let mut dock = plist::Dictionary::new();
    dock.insert("autohide".to_string(), plist::Value::Boolean(value));
    plist::Value::Dictionary(dock)
        .to_file_binary(dir.join("com.apple.dock.plist"))
        .unwrap();
}

/// How many lines a stub's log holds.
fn logged(home: &Path, log: &str) -> usize {
    std::fs::read_to_string(home.join(log)).map_or(0, |text| text.lines().count())
}

fn runs(home: &Path) -> usize {
    logged(home, "runs.log")
}

fn dock_restarts(home: &Path) -> usize {
    std::fs::read_to_string(home.join("killall.log"))
        .unwrap_or_default()
        .lines()
        .filter(|line| *line == "Dock")
        .count()
}

/// The override is what lands, and it lands once.
#[test]
fn a_host_override_is_written_once_and_restarts_the_dock_once() {
    let home = overriding(
        "niwa.dock { autohide = true }\n",
        "niwa.dock { autohide = false }\n",
        true,
    );
    applied(home.path());
    assert_eq!(runs(home.path()), 1);
    applied(home.path());
    assert_eq!(runs(home.path()), 2);

    assert_eq!(autohide_writes(home.path()), 1);
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(dock_restarts(home.path()), 1);
}

/// The module's result is the host declaration's result. The branch
/// goes the same way in both passes, so the plan's promise is kept
/// and the next plan is empty.
#[test]
fn a_branch_on_an_overridden_declaration_goes_one_way() {
    let home = overriding(
        "local dock = niwa.dock { autohide = true }\n\
         if dock.changed then\n  niwa.file(\"~/.branched\", { content = \"taken\\n\" })\nend\n",
        "niwa.dock { autohide = false }\n",
        false,
    );
    applied(home.path());
    assert!(home.path().join(".branched").is_file());

    assert_eq!(plan_exit(home.path()), Some(0));
    let again = applied(home.path());
    assert!(again.contains("nothing to do"), "{again}");
    assert_eq!(autohide_writes(home.path()), 1);
    assert_eq!(dock_restarts(home.path()), 1);
}

/// A branch on the host file's own declaration reads the same in both
/// passes. The second apply's plan finds the key in place, so the
/// branch is not taken there, and the execute pass must not take it
/// either.
#[test]
fn a_branch_on_the_host_override_goes_one_way() {
    let home = overriding(
        "niwa.dock { autohide = true }\n",
        "local dock = niwa.dock { autohide = false }\n\
         if dock.changed then\n  niwa.file(\"~/.branched\", { content = \"taken\\n\" })\nend\n",
        true,
    );
    applied(home.path());
    assert_eq!(runs(home.path()), 1);
    assert!(home.path().join(".branched").is_file());

    std::fs::remove_file(home.path().join(".branched")).unwrap();
    applied(home.path());
    assert_eq!(runs(home.path()), 2);
    assert!(!home.path().join(".branched").exists());
    assert_eq!(autohide_writes(home.path()), 1);
}

const COMMAND_BEHIND_THE_KEY: &str = "local dock = niwa.dock { autohide = true }\n\
     if dock.changed then\n  niwa.run('echo ran >>\"$HOME/runs.log\"')\nend\n";

/// The design's branch pattern behind a key a host file overrides: the
/// command runs on the apply that lands the host's value, and never
/// again. The key is written once and the Dock restarts once.
#[test]
fn a_command_behind_an_overridden_key_runs_once() {
    let home = overriding(
        COMMAND_BEHIND_THE_KEY,
        "niwa.dock { autohide = false }\n",
        false,
    );
    applied(home.path());
    assert_eq!(runs(home.path()), 1);
    let second = applied(home.path());
    assert_eq!(runs(home.path()), 1, "{second}");
    assert!(second.contains("nothing to do"), "{second}");
    assert_eq!(plan_exit(home.path()), Some(0));
    applied(home.path());
    assert_eq!(runs(home.path()), 1);

    assert_eq!(autohide_writes(home.path()), 1);
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(dock_restarts(home.path()), 1);

    // A second pass after the first apply changes nothing.
    let fresh = overriding(
        COMMAND_BEHIND_THE_KEY,
        "niwa.dock { autohide = false }\n",
        false,
    );
    let verified = applied_with(fresh.path(), &["--verify"]);
    assert!(verified.contains("verified"), "{verified}");
}

/// When the key already holds the host's value, the module's result
/// reads that nothing changed, so the command never runs.
#[test]
fn a_command_behind_an_overridden_key_never_runs_when_the_host_value_holds() {
    let home = overriding(
        COMMAND_BEHIND_THE_KEY,
        "niwa.dock { autohide = false }\n",
        false,
    );
    set_autohide(home.path(), false);
    let first = applied(home.path());
    assert!(first.contains("nothing to do"), "{first}");
    assert_eq!(runs(home.path()), 0);
    assert_eq!(plan_exit(home.path()), Some(0));
}

/// Each file records the four fields its declaration read. The module's
/// result and the host's are equal, field by field, and the plan names
/// the files the apply makes.
#[test]
fn the_overridden_and_the_winning_declaration_read_one_result() {
    let record = |prefix: &str| {
        format!(
            "niwa.file(\"~/.{prefix}-\" .. tostring(r.changed) .. \"-\" .. tostring(r.present) .. \
             \"-\" .. tostring(r.failed) .. \"-\" .. tostring(r.version), {{ content = \"x\" }})\n"
        )
    };
    let home = overriding(
        &format!("local r = niwa.dock {{ autohide = true }}\n{}", record("m")),
        &format!(
            "local r = niwa.dock {{ autohide = false }}\n{}",
            record("h")
        ),
        false,
    );
    // The module's value is in place, so the module's own spec would
    // read in sync while the host's reads a change.
    set_autohide(home.path(), true);
    let plan = stdout(&with_stubs(home.path(), &["plan"]));
    for name in [".m-true-true-false-nil", ".h-true-true-false-nil"] {
        assert!(plan.contains(name), "{name}: {plan}");
    }
    applied(home.path());
    let mut made: Vec<String> = std::fs::read_dir(home.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".m-") || name.starts_with(".h-"))
        .collect();
    made.sort();
    assert_eq!(made, [".h-true-true-false-nil", ".m-true-true-false-nil"]);
}

/// A formula a host file overrides joins the batch where the module
/// declares it and is installed once, in one invocation with its
/// neighbors. Reading the module's result is the barrier, and it reads
/// the version the host's result reads.
#[test]
fn an_overridden_formula_joins_one_batch_once() {
    let home = overriding(
        "niwa.brew.formula { \"aa\", \"jq\", \"zz\" }\n\
         local jq = niwa.brew.formula \"jq\"\n\
         niwa.file(\"~/.module-jq\", { content = tostring(jq.version) })\n",
        "local jq = niwa.brew.formula { name = \"jq\", optional = true }\n\
         niwa.file(\"~/.host-jq\", { content = tostring(jq.version) })\n",
        false,
    );
    applied(home.path());
    assert_eq!(
        std::fs::read_to_string(home.path().join("brew.log")).unwrap(),
        "install aa jq zz\n"
    );
    let module = std::fs::read_to_string(home.path().join(".module-jq")).unwrap();
    let host = std::fs::read_to_string(home.path().join(".host-jq")).unwrap();
    assert_eq!((module.as_str(), host.as_str()), ("1.0", "1.0"));
}

/// A custom kind's handlers run once, with the host's spec, where the
/// module first declares the resource. The command behind the module's
/// result runs once.
#[test]
fn an_overridden_custom_resource_applies_once_with_the_host_spec() {
    let home = overriding(
        "local thing = require(\"@self/modules/kinds\")\n\
         local r = thing { name = \"t\", value = \"module\" }\n\
         if r.changed then\n  niwa.run('echo ran >>\"$HOME/runs.log\"')\nend\n",
        "local thing = require(\"@self/modules/kinds\")\nthing { name = \"t\", value = \"host\" }\n",
        false,
    );
    write(
        home.path(),
        "modules/kinds.luau",
        "local niwa = require(\"@niwa\")\n\
         return niwa.resource(\"probe.thing\", {\n\
           check = function(h, s)\n\
             return h.exec(\"/bin/cat \\\"$HOME/thing\\\" 2>/dev/null\").stdout == s.value\n\
           end,\n\
           apply = function(h, s)\n\
             h.exec(\"printf %s \" .. s.value .. \" >\\\"$HOME/thing\\\"; echo \" .. s.value .. \" >>\\\"$HOME/applied.log\\\"\")\n\
           end,\n\
           describe = function(s) return \"thing \" .. s.value end,\n\
           reverse = false,\n\
         })\n",
    );
    for _ in 0..3 {
        applied(home.path());
    }
    assert_eq!(
        std::fs::read_to_string(home.path().join("applied.log")).unwrap(),
        "host\n"
    );
    assert_eq!(runs(home.path()), 1);
    assert_eq!(plan_exit(home.path()), Some(0));
}

/// `--only` scopes the identity by the declaration it resolves to.
/// Under the module's name the key stands, the module's result reads
/// that nothing moved, and the branch on it is taken in neither pass.
/// Under the host's name the key is written once. Each apply's
/// `--verify` passes.
#[test]
fn only_scopes_an_overridden_key_by_its_winner() {
    let module = "local r = niwa.dock { autohide = true }\n\
         if r.changed then\n  niwa.file(\"~/.branched\", { content = \"x\" })\nend\n\
         niwa.file(\"~/.plain\", { content = \"x\" })\n";
    let host = "niwa.dock { autohide = false }\nniwa.file(\"~/.hostfile\", { content = \"x\" })\n";

    let home = overriding(module, host, false);
    applied_with(home.path(), &["--only", "desktop", "--verify"]);
    assert_eq!(autohide(home.path()), None);
    assert!(!home.path().join(".branched").exists());
    assert!(home.path().join(".plain").is_file());
    assert!(!home.path().join(".hostfile").exists());
    let again = applied_with(home.path(), &["--only", "desktop"]);
    assert!(again.contains("nothing to do"), "{again}");

    let home = overriding(module, host, false);
    applied_with(home.path(), &["--only", "testbox", "--verify"]);
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 1);
    assert!(home.path().join(".hostfile").is_file());
    assert!(!home.path().join(".branched").exists());
    assert!(!home.path().join(".plain").exists());
}

/// `--no-privileged` holds the privileged declaration an identity
/// resolves to. It is counted once, as the plan counts it, and the
/// module's result reads that nothing moved in both passes.
#[test]
fn no_privileged_holds_an_overridden_privileged_run_once() {
    let home = overriding(
        &format!(
            "local r = niwa.run({RAN}, {{ unless = false, privileged = true }})\n\
             if r.changed then\n  niwa.file(\"~/.branched\", {{ content = \"x\" }})\nend\n"
        ),
        &format!("niwa.run({RAN}, {{ unless = false, privileged = true, timeout = \"1m\" }})\n"),
        false,
    );
    let output = applied_with(home.path(), &["--no-privileged", "--verify"]);
    assert!(
        output.contains("1 step needs administrator rights and was left as it is"),
        "{output}"
    );
    assert!(output.contains("verified"), "{output}");
    assert!(!home.path().join(".branched").exists());
    assert_eq!(runs(home.path()), 0);
}

/// The quiet pass resolves the key to the host's declaration. When the
/// pass that acts never makes that declaration, the key still resolves
/// to it, in both passes, and it is written once.
#[test]
fn an_override_the_acting_pass_does_not_repeat_still_resolves() {
    let home = overriding(
        "niwa.dock { autohide = true }\n",
        "local seen = niwa.file(\"~/.seen\", { content = \"x\" })\n\
         if not seen.changed then\n  niwa.dock { autohide = false }\nend\n",
        false,
    );
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(plan_exit(home.path()), Some(0));
    assert!(applied(home.path()).contains("nothing to do"));
    assert_eq!(autohide_writes(home.path()), 1);
}

/// A module declaration only the passes that read results make reads
/// the host's result, so the command behind it runs once.
#[test]
fn a_declaration_the_quiet_pass_never_makes_reads_the_winner() {
    let home = overriding(
        &format!(
            "local seen = niwa.file(\"~/.seen\", {{ content = \"x\" }})\n\
             if seen.changed then\n  local dock = niwa.dock {{ autohide = true }}\n  \
             if dock.changed then\n    niwa.run({RAN})\n  end\nend\n"
        ),
        "niwa.dock { autohide = false }\n",
        false,
    );
    set_autohide(home.path(), true);
    applied(home.path());
    assert_eq!(runs(home.path()), 1);
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 1);
    assert_eq!(plan_exit(home.path()), Some(0));
}

/// A host value built from a result field is read as the quiet pass
/// reads it, where every result says nothing changed. Both passes
/// write that value, once.
#[test]
fn a_winner_built_from_a_result_lands_as_the_quiet_pass_reads_it() {
    let home = overriding(
        "niwa.dock { autohide = true }\n",
        "local seen = niwa.file(\"~/.seen\", { content = \"x\" })\n\
         niwa.dock { autohide = seen.changed }\n",
        false,
    );
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(plan_exit(home.path()), Some(0));
    assert_eq!(autohide_writes(home.path()), 1);
}

/// An override only the plan pass sees, because the host declares the
/// key only when a result reads changed. The module's declaration
/// answers with the verdict the plan pass gave it, and the key is
/// written once.
#[test]
fn an_override_only_the_plan_pass_sees_keeps_the_plan_answer() {
    let home = overriding(
        "local dock = niwa.dock { autohide = true }\n\
         if dock.changed then\n  niwa.file(\"~/.branched\", { content = \"x\" })\nend\n",
        "local seen = niwa.file(\"~/.seen\", { content = \"x\" })\n\
         if seen.changed then\n  niwa.dock { autohide = false }\nend\n",
        false,
    );
    set_autohide(home.path(), true);
    let plan = stdout(&with_stubs(home.path(), &["plan"]));
    assert!(!plan.contains(".branched"), "{plan}");
    applied(home.path());
    assert!(!home.path().join(".branched").exists());
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 1);
}

/// The pass before the plan asks the machine nothing the plan pass
/// does not already ask, runs no command, and prints nothing: the
/// machine's name is read once, a custom check's command runs once,
/// and a line the config prints appears once.
#[test]
fn the_plan_asks_the_machine_once_and_prints_once() {
    let home = overriding(
        "local thing = require(\"@self/modules/kinds\")\n\
         thing { name = \"t\", value = \"module\" }\nprint(\"config loaded\")\n",
        "local thing = require(\"@self/modules/kinds\")\nthing { name = \"t\", value = \"host\" }\n",
        false,
    );
    write(
        home.path(),
        "modules/kinds.luau",
        "local niwa = require(\"@niwa\")\n\
         return niwa.resource(\"probe.thing\", {\n\
           check = function(h, s) return h.exec(\"count \" .. s.value).code == 1 end,\n\
           apply = function(h, s) end,\n\
           describe = function(s) return \"thing \" .. s.value end,\n\
           reverse = false,\n\
         })\n",
    );
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
    assert_eq!(logged(home.path(), "scutil.log"), 1);
    assert_eq!(
        std::fs::read_to_string(home.path().join("count.log")).unwrap(),
        "host\n"
    );
    assert_eq!(stdout(&plan).matches("config loaded").count(), 1);
}

/// After two applies, `explain` tells the override story the design
/// shows, the apply's count is the plan's, the dashboard has nothing
/// waiting to change, and undo of the first apply restores the key.
#[test]
fn the_screens_tell_one_story_about_an_override() {
    let home = overriding(
        COMMAND_BEHIND_THE_KEY,
        "niwa.dock { autohide = false }\n",
        false,
    );
    let plan = stdout(&with_stubs(home.path(), &["plan"]));
    assert!(plan.contains("2 would change"), "{plan}");
    let first = applied(home.path());
    assert!(first.contains("2 checked · 2 changed"), "{first}");
    applied(home.path());

    let explain = stdout(&with_stubs(home.path(), &["explain", "dock.autohide"]));
    let lines: Vec<Vec<&str>> = explain
        .lines()
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert_eq!(lines[1], ["declared", "true", "modules/desktop.luau:2"]);
    assert_eq!(
        lines[2],
        [
            "overridden",
            "false",
            "hosts/testbox.luau:2",
            "<-",
            "wins",
            "on",
            "this",
            "machine"
        ]
    );
    assert_eq!(lines[3], ["actual", "false"]);
    assert!(lines.contains(&vec!["history", "1", "change"]), "{explain}");

    let dashboard = stdout(&with_stubs(home.path(), &[]));
    // The command ran once and is no longer declared, which the
    // dashboard offers as a proposal. Nothing waits to change.
    assert!(dashboard.contains("1 resource"), "{dashboard}");
    assert!(!dashboard.contains("would change"), "{dashboard}");

    let undone = with_stubs(home.path(), &["undo", "--yes"]);
    assert_eq!(undone.status.code(), Some(0), "{}", stderr(&undone));
    assert_eq!(autohide(home.path()), None);
}
