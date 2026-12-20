//! A key a host file overrides, across the two passes of apply. The
//! host's declaration is the one that lands, at its own place in the
//! config. A declaration it overrides writes nothing, and answers the
//! config with the verdict of the host's declaration: in the plan pass
//! as the plan pass compares it, and in the execute pass as the plan
//! pass answered. Everything runs the real binary in a throwaway home,
//! with stub `scutil`, `killall` and `brew` on PATH.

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

/// A home whose module and host file both declare things, with the
/// init's own lines between them, and stub tools on PATH: `scutil`
/// names the machine `testbox` and logs each call, `killall` logs what
/// it was asked to restart, `brew` logs its arguments and leaves a
/// receipt for each name it installs except `nope`, which fails, and
/// `count` logs each call.
fn home(module: &str, between: &str, host: &str) -> tempfile::TempDir {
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
                 test \"$name\" = nope && exit 1\n  \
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
    write(
        home.path(),
        "init.luau",
        &config(&format!(
            "require(\"@self/modules/desktop\")\n{between}niwa.host()\n"
        )),
    );
    home
}

/// A home `home` builds. With `pending`, a run whose guard never holds
/// keeps every apply's execute pass going, and that pass meets the
/// module's declaration before the host file's.
fn overriding(module: &str, host: &str, pending: bool) -> tempfile::TempDir {
    let run = if pending {
        format!("niwa.run({RAN}, {{ unless = false }})\n")
    } else {
        String::new()
    };
    home(module, &run, host)
}

/// Run a verb in a home `home` built, with its stubs on PATH.
fn with_stubs(home: &Path, args: &[&str]) -> Output {
    command(home)
        .args(args)
        .env("PATH", home.join("bin"))
        .output()
        .unwrap()
}

fn apply_output(home: &Path, flags: &[&str]) -> Output {
    let mut args = vec!["apply", "--yes", "--dirty"];
    args.extend(flags);
    with_stubs(home, &args)
}

fn applied(home: &Path) -> String {
    applied_with(home, &[])
}

fn applied_with(home: &Path, flags: &[&str]) -> String {
    let output = apply_output(home, flags);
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
    let Ok(bytes) = std::fs::read(home.join(".local/state/niwa/journal.json")) else {
        return 0;
    };
    let journal: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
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
    set_dock(home, &[("autohide", plist::Value::Boolean(value))]);
}

/// Lay the Dock's preferences with these keys and nothing else.
fn set_dock(home: &Path, keys: &[(&str, plist::Value)]) {
    let dir = home.join("Library/Preferences");
    std::fs::create_dir_all(&dir).unwrap();
    let dock: plist::Dictionary = keys
        .iter()
        .map(|(key, value)| ((*key).to_string(), value.clone()))
        .collect();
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

/// The names in the home that start with `prefix`, sorted.
fn made(home: &Path, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(home)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(prefix))
        .collect();
    names.sort();
    names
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

/// The module's result is the host declaration's verdict. The branch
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
    assert_eq!(
        [made(home.path(), ".m-"), made(home.path(), ".h-")].concat(),
        [".m-true-true-false-nil", ".h-true-true-false-nil"]
    );
}

/// A formula a host file overrides is installed where the host declares
/// it. The module's declarations of it join no batch, and its result
/// is the plan's verdict for the host's declaration, which names no
/// version. Reading the host's result is the barrier, and it reads the
/// version installed.
#[test]
fn an_overridden_formula_installs_where_the_host_declares_it() {
    let home = overriding(
        "niwa.brew.formula { \"aa\", \"jq\", \"zz\" }\n\
         local jq = niwa.brew.formula \"jq\"\n\
         niwa.file(\"~/.module-jq\", { content = tostring(jq.changed) .. \"-\" .. tostring(jq.version) })\n",
        "local jq = niwa.brew.formula { name = \"jq\", optional = true }\n\
         niwa.file(\"~/.host-jq\", { content = tostring(jq.changed) .. \"-\" .. tostring(jq.version) })\n",
        false,
    );
    applied(home.path());
    assert_eq!(
        std::fs::read_to_string(home.path().join("brew.log")).unwrap(),
        "install aa zz\ninstall jq\n"
    );
    let module = std::fs::read_to_string(home.path().join(".module-jq")).unwrap();
    let host = std::fs::read_to_string(home.path().join(".host-jq")).unwrap();
    assert_eq!((module.as_str(), host.as_str()), ("true-nil", "true-1.0"));
}

/// The host's value is built from `version`, which is nil in the plan
/// pass and the installed version in the execute pass, so the winner's
/// spec differs between the passes. The winner is the declaration at
/// the winner's place, whatever its spec there: it still writes, once,
/// and the module's other value writes nothing.
#[test]
fn a_winner_whose_spec_differs_between_the_passes_still_writes() {
    let home = overriding(
        "niwa.dock { tilesize = 30 }\n",
        "local j = niwa.brew.formula \"jq\"\n\
         niwa.dock { tilesize = if j.version then 48 else 36 }\n",
        false,
    );
    let cellar = home.path().join("brew/Cellar/jq/1.7");
    std::fs::create_dir_all(&cellar).unwrap();
    std::fs::write(cellar.join("INSTALL_RECEIPT.json"), "{}").unwrap();
    applied(home.path());
    let dock =
        plist::Value::from_file(home.path().join("Library/Preferences/com.apple.dock.plist"))
            .unwrap();
    let tilesize = dock.as_dictionary().unwrap().get("tilesize").cloned();
    assert_eq!(tilesize, Some(plist::Value::Integer(48.into())));
    let journal: serde_json::Value = serde_json::from_slice(
        &std::fs::read(home.path().join(".local/state/niwa/journal.json")).unwrap(),
    )
    .unwrap();
    let writes = journal["applies"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|apply| apply["steps"].as_array().unwrap())
        .filter(|step| step["identity"] == "defaults:com.apple.dock:tilesize")
        .count();
    assert_eq!(writes, 1);
}

/// A custom kind's handlers run once, with the host's spec, where the
/// host declares the resource. The command behind the module's result
/// runs once.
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

/// A module both files require. The module's result passes through
/// it, so the host file can branch on it.
const SHARED: &str = "local held = {}\n\
     return {\n  put = function(r) held.r = r end,\n  get = function() return held.r end,\n}\n";

/// `--only` scopes the identity by the declaration it resolves to.
/// Under the module's name the key stands, the module's result reads
/// that nothing moved, and the branch on it is taken in neither pass.
/// Under the host's name the key is written once, and the module's
/// result reads the host's verdict in both passes: a branch in the
/// host file on it is taken. Each apply's `--verify` passes.
#[test]
fn only_scopes_an_overridden_key_by_its_winner() {
    let module = "local shared = require(\"@self/modules/shared\")\n\
         local r = niwa.dock { autohide = true }\n\
         shared.put(r)\n\
         if r.changed then\n  niwa.file(\"~/.branched\", { content = \"x\" })\nend\n\
         niwa.file(\"~/.plain\", { content = \"x\" })\n";
    let host = "local shared = require(\"@self/modules/shared\")\n\
         niwa.dock { autohide = false }\n\
         niwa.file(\"~/.hostfile\", { content = \"x\" })\n\
         if shared.get().changed then\n  niwa.file(\"~/.host-branched\", { content = \"x\" })\nend\n";

    let home = overriding(module, host, false);
    write(home.path(), "modules/shared.luau", SHARED);
    applied_with(home.path(), &["--only", "desktop", "--verify"]);
    assert_eq!(autohide(home.path()), None);
    assert!(!home.path().join(".branched").exists());
    assert!(home.path().join(".plain").is_file());
    assert!(!home.path().join(".hostfile").exists());
    let again = applied_with(home.path(), &["--only", "desktop"]);
    assert!(again.contains("nothing to do"), "{again}");

    // The module's value is in place, so the module's own spec reads
    // in sync, while the host's reads a change.
    let home = overriding(module, host, false);
    write(home.path(), "modules/shared.luau", SHARED);
    set_autohide(home.path(), true);
    applied_with(home.path(), &["--only", "testbox", "--verify"]);
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 1);
    assert!(home.path().join(".hostfile").is_file());
    assert!(home.path().join(".host-branched").is_file());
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

/// A known limit: a module declaration only the passes that read
/// results make. In the quiet pass the host's declaration overrides
/// nothing, so the quiet pass names no winner, and the module's
/// declaration answers with its own verdict, as at c112137. The key
/// already holds the module's value, so the command behind it never
/// runs. The host's value lands once, and the plan then empties.
#[test]
fn a_declaration_the_quiet_pass_never_makes_answers_its_own_verdict() {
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
    assert_eq!(runs(home.path()), 0);
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 1);
    assert_eq!(plan_exit(home.path()), Some(0));
}

/// A declaration after the host's, of the key the host wins, reads the
/// plan's verdict for the host's declaration in the execute pass too.
/// There the host's value has already landed, so a fresh comparison
/// would read that nothing changes.
#[test]
fn a_declaration_after_the_host_reads_the_plan_answer() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "hosts/testbox.luau",
        &config("niwa.dock { autohide = false }\n"),
    );
    write(
        home.path(),
        "init.luau",
        &config(
            "niwa.host()\nlocal seen = niwa.file(\"~/.seen\", { content = \"x\" })\n\
             if seen.changed then\n  local d = niwa.dock { autohide = true }\n  \
             niwa.file(\"~/.late-\" .. tostring(d.changed), { content = \"x\" })\nend\n",
        ),
    );
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for tool in ["scutil", "killall"] {
        let body = if tool == "scutil" {
            "echo testbox"
        } else {
            "true"
        };
        let path = bin.join(tool);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        std::fs::set_permissions(&path, permissions).unwrap();
    }
    let plan = stdout(&with_stubs(home.path(), &["plan"]));
    assert!(plan.contains(".late-true"), "{plan}");
    let output = applied_with(home.path(), &["--verify"]);
    assert!(output.contains("verified"), "{output}");
    assert_eq!(made(home.path(), ".late-"), [".late-true"]);
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 1);
}

/// An override only the plan pass sees, because the host declares the
/// key only when a result reads changed. The quiet pass names no
/// winner, so the module's declaration answers with its own verdict in
/// the plan pass, and with that verdict again in the execute pass. The
/// key is written once.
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

/// A custom kind whose check asks the stub `count` with the spec's
/// value, so `count.log` holds one line per check.
const COUNT_KIND: &str = "local niwa = require(\"@niwa\")\n\
     return niwa.resource(\"probe.thing\", {\n\
       check = function(h, s) return h.exec(\"count \" .. s.value).code == 1 end,\n\
       apply = function(h, s) end,\n\
       describe = function(s) return \"thing \" .. s.value end,\n\
       reverse = false,\n\
     })\n";

/// A module line that declares the counting kind's resource.
const THING: &str = "local thing = require(\"@self/modules/kinds\")\n\
     thing { name = \"t\", value = \"pass\" }\n";

/// A host value the quiet pass reads as true and every plan pass as
/// false: the `present` of a run that never succeeds.
const PRESENT_HOST: &str = "local p = niwa.run('/usr/bin/false', { unless = false, optional = true })\n\
     niwa.dock { autohide = p.present }\n";

/// A module that raises an error when its Dock result reads changed,
/// with a line printed before and after.
const WOULD_FAIL: &str = "print(\"before\")\n\
     local r = niwa.dock { autohide = false }\n\
     if r.changed then error(\"boom\") end\n\
     print(\"after\")\n";

/// A module that declares the Dock key, counts the plan pass, prints a
/// line, and then fails in every plan pass: the file it declares reads
/// changed there, and unchanged in the quiet pass.
const BROKEN: &str = "local thing = require(\"@self/modules/kinds\")\n\
     thing { name = \"t\", value = \"pass\" }\n\
     niwa.dock { autohide = true }\n\
     print(\"loaded\")\n\
     local f = niwa.file(\"~/.f\", { content = \"x\" })\n\
     if f.changed then error(\"broken\") end\n";

/// The pass before the plan asks the machine nothing and prints
/// nothing: the machine's name is read once, and a line the config
/// prints appears once. A custom check runs three times in the plan
/// pass: with the module's spec where the module declares the
/// resource, with the host's spec there for the early answer, and
/// with the host's spec where the host declares it. Its command
/// carries a call number, so the run's memo of commands cannot hide a
/// call. The quiet pass named the winner the plan pass declares, so
/// the config plans once: a second plan pass would log three more.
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
        "local niwa = require(\"@niwa\")\nlocal n = 0\n\
         return niwa.resource(\"probe.thing\", {\n\
           check = function(h, s)\n\
             n = n + 1\n\
             return h.exec(\"count \" .. s.value .. \" \" .. n).code == 1\n\
           end,\n\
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
        "module 1\nhost 2\nhost 3\n"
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

/// The host's value is built from a result that changes on every
/// apply. The quiet pass reads every result as unchanged, so it reads
/// the host's value equal to the module's and names no override. Each
/// apply writes the key at most once, and after the first it holds.
#[test]
fn a_host_value_the_quiet_pass_reads_as_the_modules_is_written_once() {
    let home = overriding(
        "niwa.dock { autohide = false }\n",
        "local p = niwa.run('/usr/bin/true', { unless = false })\n\
         niwa.dock { autohide = p.changed }\n",
        false,
    );
    for round in 1..=3 {
        let before = autohide_writes(home.path());
        applied(home.path());
        assert!(
            autohide_writes(home.path()) - before <= 1,
            "apply {round} wrote the key twice"
        );
    }
    assert_eq!(autohide_writes(home.path()), 1);
    assert_eq!(autohide(home.path()), Some(true));
    assert_eq!(dock_restarts(home.path()), 1);
}

/// A command between the module's declaration and the host file reads
/// the key as the machine stands there: the host's value lands at the
/// host's place, after the command.
#[test]
fn a_command_between_the_module_and_the_host_reads_the_machine_as_it_stood() {
    let home = home(
        "niwa.dock { autohide = true }\n",
        "niwa.run('v=$(/usr/bin/plutil -extract autohide raw \"$HOME/Library/Preferences/com.apple.dock.plist\" \
         2>/dev/null) && echo \"$v\" >>\"$HOME/seen.log\" || echo none >>\"$HOME/seen.log\"', { unless = false })\n",
        "niwa.dock { autohide = false }\n",
    );
    applied(home.path());
    assert_eq!(
        std::fs::read_to_string(home.path().join("seen.log")).unwrap(),
        "none\n"
    );
    assert_eq!(autohide(home.path()), Some(false));
}

/// The module declares the host's own value. A declaration with the
/// winner's spec is no loser: it writes at its own place and reads its
/// own verdict in both passes. A command between them sees the value,
/// the host's declaration finds it in sync, and the key is written
/// once.
#[test]
fn a_module_declaration_with_the_hosts_value_writes_it_at_its_place() {
    let home = home(
        "local dock = niwa.dock { autohide = false }\n\
         if dock.changed then\n  niwa.file(\"~/.branched\", { content = \"x\" })\nend\n",
        "niwa.run('v=$(/usr/bin/plutil -extract autohide raw \"$HOME/Library/Preferences/com.apple.dock.plist\" \
         2>/dev/null) && echo \"$v\" >>\"$HOME/seen.log\" || echo none >>\"$HOME/seen.log\"', { unless = false })\n",
        "niwa.dock { autohide = false }\n",
    );
    applied(home.path());
    assert_eq!(
        std::fs::read_to_string(home.path().join("seen.log")).unwrap(),
        "false\n"
    );
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 1);
    assert!(home.path().join(".branched").is_file());
}

/// The plan's winner of the key sits behind `if not j.version`, which
/// every plan pass takes and the execute pass does not. Another
/// declaration of the key with the same value, in the host file or in
/// the module, writes it at its own place: the key is written once,
/// and the plan after the apply is empty.
#[test]
fn a_winner_the_execute_pass_does_not_reach_leaves_the_same_value_to_write() {
    let branch = "local j = niwa.brew.formula \"jq\"\n\
         if not j.version then niwa.dock { autohide = false } end\n";
    for (module, host) in [
        (
            String::new(),
            format!("niwa.dock {{ autohide = false }}\n{branch}"),
        ),
        (
            "niwa.dock { autohide = false }\n".to_string(),
            branch.to_string(),
        ),
    ] {
        let home = overriding(&module, &host, false);
        let cellar = home.path().join("brew/Cellar/jq/1.7");
        std::fs::create_dir_all(&cellar).unwrap();
        std::fs::write(cellar.join("INSTALL_RECEIPT.json"), "{}").unwrap();
        set_autohide(home.path(), true);
        applied(home.path());
        assert_eq!(autohide(home.path()), Some(false), "{module}");
        assert_eq!(autohide_writes(home.path()), 1, "{module}");
        assert_eq!(plan_exit(home.path()), Some(0), "{module}");
    }
}

/// The module's run and the host's run share a spec, and only the
/// host's is privileged, which the spec leaves out. Under
/// `--no-privileged` the host's run is held, and the module's runs and
/// reads its own verdict in both passes: the plan's branch is the
/// apply's, and the second apply has nothing to do.
#[test]
fn a_same_spec_run_under_no_privileged_takes_the_plans_branch() {
    let home = home(
        "local r = niwa.run('echo ran >>\"$HOME/runs.log\"; /usr/bin/touch \"$HOME/x\"', { creates = \"~/x\" })\n\
         if r.changed then niwa.file(\"~/.branched\", { content = \"x\" }) end\n",
        "",
        "niwa.run('echo ran >>\"$HOME/runs.log\"; /usr/bin/touch \"$HOME/x\"', \
         { creates = \"~/x\", privileged = true })\n",
    );
    let plan = stdout(&with_stubs(home.path(), &["plan"]));
    assert!(plan.contains("~/.branched"), "{plan}");
    applied_with(home.path(), &["--no-privileged"]);
    assert_eq!(runs(home.path()), 1);
    assert!(home.path().join(".branched").is_file());
    let again = applied_with(home.path(), &["--no-privileged"]);
    assert!(again.contains("nothing to do"), "{again}");
}

/// The module declares the host's own value of a custom resource whose
/// check reads Lua state the init sets between the module and the host
/// file. The module reads its own verdict in both passes, so the apply
/// runs no command the plan did not list.
#[test]
fn a_same_spec_custom_check_runs_no_command_the_plan_did_not_list() {
    let home = home(
        &format!(
            "local thing = require(\"@self/modules/kinds\")\n\
             local r = thing {{ name = \"t\", value = \"host\" }}\n\
             if r.changed then niwa.run({RAN}) end\n"
        ),
        "require(\"@self/modules/state\").set()\n",
        "local thing = require(\"@self/modules/kinds\")\nthing { name = \"t\", value = \"host\" }\n",
    );
    write(
        home.path(),
        "modules/kinds.luau",
        "local niwa = require(\"@niwa\")\nlocal st = require(\"@self/modules/state\")\n\
         return niwa.resource(\"probe.thing\", {\n\
           check = function(h, s)\n\
             if not st.ready() then return true end\n\
             return h.exec(\"/bin/cat \\\"$HOME/thing\\\" 2>/dev/null\").stdout == s.value\n\
           end,\n\
           apply = function(h, s) h.exec(\"printf %s \" .. s.value .. \" >\\\"$HOME/thing\\\"\") end,\n\
           describe = function(s) return \"thing \" .. s.value end,\n\
           reverse = false,\n\
         })\n",
    );
    write(home.path(), "modules/state.luau", STATE);
    let plan = stdout(&with_stubs(home.path(), &["plan"]));
    assert!(!plan.contains("runs.log"), "{plan}");
    applied(home.path());
    assert_eq!(runs(home.path()), 0);
    assert_eq!(
        std::fs::read_to_string(home.path().join("thing")).unwrap(),
        "host"
    );
    assert_eq!(plan_exit(home.path()), Some(0));
}

/// A custom kind that copies a file. Its check reads the copy.
const COPY_KIND: &str = "return niwa.resource(\"probe.copy\", {\n\
  check = function(h, s)\n\
    return h.exec(\"/bin/cat \\\"$HOME/out-\" .. s.name .. \"\\\" 2>/dev/null\").stdout == s.want\n\
  end,\n\
  apply = function(h, s)\n\
    h.exec(\"/bin/cat \\\"$HOME/\" .. s.from .. \"\\\" >\\\"$HOME/out-\" .. s.name .. \"\\\" 2>/dev/null\")\n\
  end,\n\
  describe = function(s) return \"copy \" .. s.from end,\n\
  reverse = false,\n\
})\n";

/// The host's spec of a custom resource reads a file the init declares
/// between the module and the host file. The handlers run at the
/// host's place, after the file exists, so the first apply does what
/// its plan promised.
#[test]
fn a_custom_winner_runs_after_the_file_it_reads() {
    let home = home(
        "local copy = require(\"@self/modules/kinds\")\n\
         copy { name = \"t\", from = \"module-src\", want = \"m\" }\n",
        "niwa.file(\"~/host-src\", { content = \"hello\" })\n",
        "local copy = require(\"@self/modules/kinds\")\n\
         copy { name = \"t\", from = \"host-src\", want = \"hello\" }\n",
    );
    write(home.path(), "modules/kinds.luau", &config(COPY_KIND));
    applied(home.path());
    assert_eq!(
        std::fs::read_to_string(home.path().join("out-t")).unwrap(),
        "hello"
    );
    assert_eq!(plan_exit(home.path()), Some(0));
}

/// The host's command fails. The apply stops at the host's place, and
/// what the config declares before it, between the module and the
/// host file, is applied.
#[test]
fn a_failing_winner_stops_the_apply_where_the_host_declares_it() {
    let home = home(
        "niwa.run('/usr/bin/false', { unless = false })\n",
        "niwa.file(\"~/.between\", { content = \"x\" })\n",
        "niwa.run('/usr/bin/false', { unless = false, timeout = \"1m\" })\n",
    );
    let output = apply_output(home.path(), &[]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert!(home.path().join(".between").is_file());
    let screen = format!("{}{}", stdout(&output), stderr(&output));
    assert!(
        screen.contains("1 change applied · 1 not reached"),
        "{screen}"
    );
}

/// The host's value is built from `present` of an optional command
/// that always fails. The quiet pass reads `present` as true, and every
/// real pass reads it as false. The key holds what the real passes
/// declare, written once.
#[test]
fn a_host_value_built_from_present_lands_as_the_real_passes_declare_it() {
    let home = overriding(
        "niwa.dock { autohide = false }\n",
        "local p = niwa.run('/usr/bin/false', { unless = false, optional = true })\n\
         niwa.dock { autohide = p.present }\n",
        false,
    );
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(false));
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 1);
}

/// The host's value is built from `changed`, which the first apply
/// reads as true and every later one as false. Each apply writes what
/// its own passes declare, once, and the plan then empties.
#[test]
fn a_host_value_built_from_changed_lands_as_each_apply_declares_it() {
    let home = overriding(
        "niwa.dock { autohide = true }\n",
        "local seen = niwa.file(\"~/.seen\", { content = \"x\" })\n\
         niwa.dock { autohide = seen.changed }\n",
        false,
    );
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(true));
    assert_eq!(autohide_writes(home.path()), 1);
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 2);
    assert_eq!(plan_exit(home.path()), Some(0));
}

/// The host declares the key only when a result reads unchanged, which
/// the quiet pass always reads and the first apply does not. The first
/// apply writes the module's value, the only one its passes declare.
/// The second writes the host's. Each writes once.
#[test]
fn a_host_declaration_the_first_apply_does_not_make_lands_on_the_next() {
    let home = overriding(
        "niwa.dock { autohide = true }\n",
        "local seen = niwa.file(\"~/.seen\", { content = \"x\" })\n\
         if not seen.changed then\n  niwa.dock { autohide = false }\nend\n",
        false,
    );
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(true));
    assert_eq!(autohide_writes(home.path()), 1);
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 2);
    assert_eq!(plan_exit(home.path()), Some(0));
    assert!(applied(home.path()).contains("nothing to do"));
}

/// `niwa.host()` runs only when a result reads unchanged. The first
/// apply loads no host file and writes the module's value; the second
/// loads it and writes the host's.
#[test]
fn a_conditional_host_call_lands_on_the_apply_that_makes_it() {
    let home = home(
        "niwa.dock { autohide = true }\n",
        "",
        "niwa.dock { autohide = false }\n",
    );
    write(
        home.path(),
        "init.luau",
        &config(
            "require(\"@self/modules/desktop\")\n\
             local seen = niwa.file(\"~/.seen\", { content = \"x\" })\n\
             if not seen.changed then niwa.host() end\n",
        ),
    );
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(true));
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(false));
    assert_eq!(autohide_writes(home.path()), 2);
}

/// The host's declaration sits in a `niwa.once` body. The quiet pass
/// runs the body on every run; the real passes run it on the first
/// apply only. Each apply writes what its own passes declare, once:
/// the host's value, then the module's.
#[test]
fn a_host_declaration_inside_once_lands_on_the_apply_that_runs_it() {
    let home = overriding(
        "niwa.dock { autohide = true }\n",
        "niwa.once(\"host-dock\", function()\n  niwa.dock { autohide = false }\nend)\n",
        false,
    );
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(false));
    applied(home.path());
    assert_eq!(autohide(home.path()), Some(true));
    assert_eq!(autohide_writes(home.path()), 2);
    assert!(applied(home.path()).contains("nothing to do"));
    assert_eq!(autohide_writes(home.path()), 2);
}

/// A config that raises an error only when a result reads unchanged,
/// and one whose conflict appears only then. The quiet pass reads every
/// result as unchanged and fails on both. The run goes on without it:
/// the plan lists the change and the apply makes it.
#[test]
fn a_config_that_fails_only_in_the_quiet_pass_plans_and_applies_as_before() {
    let fails = home(
        "niwa.dock { autohide = true }\n",
        "local f = niwa.file(\"~/.f\", { content = \"x\" })\n\
         if not f.changed then error(\"only when unchanged\") end\n",
        "niwa.dock { autohide = false }\n",
    );
    let conflicts = home(
        "niwa.dock { autohide = true }\n\
         local f = niwa.file(\"~/.f\", { content = \"x\" })\n\
         if not f.changed then require(\"@self/modules/other\") end\n",
        "",
        "niwa.dock { autohide = false }\n",
    );
    write(
        conflicts.path(),
        "modules/other.luau",
        &config("niwa.dock { tilesize = 48, autohide = false }\n"),
    );
    for home in [fails, conflicts] {
        let plan = with_stubs(home.path(), &["plan"]);
        assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
        applied(home.path());
        assert!(home.path().join(".f").is_file());
        assert_eq!(autohide(home.path()), Some(false));
    }
}

/// The config runs twice in a plan, and each run has its own time
/// limit. A config that takes more than half the limit plans, though
/// the two runs together take more than the limit. One that takes more
/// than the limit fails once, with one message. One that runs past it
/// only in a plan pass that answered early runs past it twice.
#[test]
fn the_time_limit_holds_each_run_of_the_config_alone() {
    let spin = |seconds: &str| {
        let home = tempfile::tempdir().unwrap();
        write(
            home.path(),
            "init.luau",
            &config(&format!(
                "local t = os.clock()\nwhile os.clock() - t < {seconds} do end\n\
                 niwa.file(\"~/.f\", {{ content = \"x\" }})\n"
            )),
        );
        let output = command(home.path())
            .args(["plan"])
            .env("NIWA_SCRIPT_CAP", "3s")
            .output()
            .unwrap();
        (output.status.code(), stderr(&output))
    };
    let (code, error) = spin("1.6");
    assert_eq!(code, Some(2), "{error}");
    let (code, error) = spin("4");
    assert_eq!(code, Some(1), "{error}");
    assert_eq!(
        error.matches("ran past its time limit").count(),
        1,
        "{error}"
    );

    // Behind a result only the plan pass reads changed, the quiet run
    // stays short and names the host's winner. The plan pass that
    // answered early runs past the limit, and the one with no winners
    // runs past it again: the limit twice before the run fails.
    let home = overriding(
        &format!(
            "{THING}local d = niwa.dock {{ autohide = true }}
             local f = niwa.file(\"~/.f\", {{ content = \"x\" }})
             if f.changed then\n  local t = os.clock()\n  while os.clock() - t < 4 do end\nend\n"
        ),
        "niwa.dock { autohide = false }\n",
        false,
    );
    write(home.path(), "modules/kinds.luau", COUNT_KIND);
    let started = std::time::Instant::now();
    let plan = command(home.path())
        .args(["plan"])
        .env("PATH", home.path().join("bin"))
        .env("NIWA_SCRIPT_CAP", "3s")
        .output()
        .unwrap();
    let error = stderr(&plan);
    assert_eq!(plan.status.code(), Some(1), "{error}");
    assert!(started.elapsed() >= std::time::Duration::from_secs(6));
    assert_eq!(logged(home.path(), "count.log"), 2);
    assert_eq!(
        error.matches("ran past its time limit").count(),
        1,
        "{error}"
    );
}

/// A known limit: the module's result in the execute pass is the
/// plan's verdict for the host's declaration, not what the host's
/// declaration then did. Here the host's optional formula fails to
/// install: the host's result reads failed, and the module's still
/// reads the change the plan predicted.
#[test]
fn a_loser_reads_the_plan_prediction_when_the_winner_fails() {
    let record = |prefix: &str| {
        format!(
            "niwa.file(\"~/.{prefix}-\" .. tostring(r.changed) .. \"-\" .. tostring(r.failed), {{ content = \"x\" }})\n"
        )
    };
    let home = overriding(
        &format!("local r = niwa.brew.formula \"nope\"\n{}", record("m")),
        &format!(
            "local r = niwa.brew.formula {{ name = \"nope\", optional = true }}\n{}",
            record("h")
        ),
        false,
    );
    applied(home.path());
    assert_eq!(
        [made(home.path(), ".m-"), made(home.path(), ".h-")].concat(),
        [".m-true-false", ".h-false-true"]
    );
}

/// A known limit: the host declares the key only when a result reads
/// changed, which the quiet pass never reads. The quiet pass names no
/// winner, so the module's declaration answers with its own verdict,
/// and a command behind it runs on every apply while the key holds the
/// host's value.
#[test]
fn a_host_declaration_behind_a_changed_result_keeps_the_command_running() {
    let home = overriding(
        COMMAND_BEHIND_THE_KEY,
        "local p = niwa.run('/usr/bin/true', { unless = false })\n\
         if p.changed then\n  niwa.dock { autohide = false }\nend\n",
        false,
    );
    set_autohide(home.path(), false);
    for round in 1..=3 {
        applied(home.path());
        assert_eq!(runs(home.path()), round);
        assert_eq!(plan_exit(home.path()), Some(2));
    }
    assert_eq!(autohide_writes(home.path()), 0);
}

/// A known limit: the quiet pass reads the host's value as true, built
/// from `present`, which is the module's value, so it names no
/// override of the module. Every real pass declares false. The
/// module's declaration answers with its own verdict, and a command
/// behind it runs on every apply while the key holds the host's value.
/// The host's declaration overrides nothing in the quiet pass, so the
/// quiet pass names no winner, and every plan plans once.
#[test]
fn a_host_value_the_quiet_pass_reads_as_the_modules_keeps_the_command_running() {
    let home = overriding(
        &format!("{THING}{COMMAND_BEHIND_THE_KEY}"),
        PRESENT_HOST,
        false,
    );
    write(home.path(), "modules/kinds.luau", COUNT_KIND);
    for round in 1..=3 {
        applied(home.path());
        assert_eq!(runs(home.path()), round);
        let before = logged(home.path(), "count.log");
        assert_eq!(plan_exit(home.path()), Some(2));
        assert_eq!(logged(home.path(), "count.log") - before, 1);
    }
    assert_eq!(autohide_writes(home.path()), 1);
    assert_eq!(autohide(home.path()), Some(false));
}

/// The quiet pass reads the host's value as true, built from
/// `present`, and every real pass declares false, the module's own
/// value. The plan pass that answered the module's declaration with
/// the verdict for true is thrown away, and the config plans again
/// with no winner for the key. The module's declaration answers with
/// its own verdict, as it does with no early answers: the command runs
/// on the first apply only, and the key is written once. The host's
/// run of `/usr/bin/false` stays in every plan.
#[test]
fn a_command_behind_a_key_the_quiet_pass_reads_wrong_runs_once() {
    let home = overriding(
        "local dock = niwa.dock { autohide = false }\n\
         if dock.changed then\n  niwa.run('echo ran >>\"$HOME/runs.log\"')\nend\n",
        "local p = niwa.run('/usr/bin/false', { unless = false, optional = true })\n\
         niwa.dock { autohide = p.present }\n",
        false,
    );
    for round in 1..=3 {
        applied(home.path());
        assert_eq!(runs(home.path()), 1, "apply {round}");
        assert_eq!(autohide_writes(home.path()), 1, "apply {round}");
    }
    assert_eq!(autohide(home.path()), Some(false));
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2));
    let plan = stdout(&plan);
    assert!(plan.contains("run:/usr/bin/false"), "{plan}");
    assert!(plan.contains("1 would change"), "{plan}");
}

/// Three plan passes at most. The first answers the module's autohide
/// with the host's value the quiet pass read, which the plan pass does
/// not declare. The second drops that winner, so the module's autohide
/// reads its own change, and the host's tile size, built from that
/// result, no longer matches the winner the second pass answered the
/// module's tile size with. The third has no winners at all, and plans
/// as a run with no early answers. Had it kept the winner of the
/// minimize effect, the module's tile size would read its own change
/// there, the host's minimize effect built from it would disagree too,
/// and a fourth pass would run. A custom check logs one line per plan
/// pass, and the line the config prints appears once.
#[test]
fn a_plan_pass_that_disagrees_twice_plans_a_third_time_without_winners() {
    let home = overriding(
        "local shared = require(\"@self/modules/shared\")\n\
         local thing = require(\"@self/modules/kinds\")\n\
         thing { name = \"t\", value = \"pass\" }\n\
         shared.put(\"autohide\", niwa.dock { autohide = false })\n\
         shared.put(\"tilesize\", niwa.dock { tilesize = 64 })\n\
         niwa.dock { minimize_effect = \"scale\" }\n\
         print(\"config loaded\")\n",
        "local shared = require(\"@self/modules/shared\")\n\
         local p = niwa.run('/usr/bin/false', { unless = false, optional = true })\n\
         niwa.dock { autohide = p.present }\n\
         niwa.dock { tilesize = shared.get(\"autohide\").changed and 32 or 48 }\n\
         niwa.dock { minimize_effect = shared.get(\"tilesize\").changed and \"genie\" or \"suck\" }\n",
        false,
    );
    write(
        home.path(),
        "modules/shared.luau",
        "local held = {}\n\
         return {\n  put = function(k, r) held[k] = r end,\n  get = function(k) return held[k] end,\n}\n",
    );
    write(home.path(), "modules/kinds.luau", COUNT_KIND);
    set_dock(
        home.path(),
        &[
            ("autohide", plist::Value::Boolean(true)),
            ("tilesize", plist::Value::Integer(48.into())),
        ],
    );
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
    assert_eq!(logged(home.path(), "count.log"), 3);
    assert_eq!(stdout(&plan).matches("config loaded").count(), 1);
    applied(home.path());
    let dock =
        plist::Value::from_file(home.path().join("Library/Preferences/com.apple.dock.plist"))
            .unwrap();
    let dock = dock.as_dictionary().unwrap();
    assert_eq!(dock.get("autohide"), Some(&plist::Value::Boolean(false)));
    assert_eq!(
        dock.get("tilesize"),
        Some(&plist::Value::Integer(32.into()))
    );
    assert_eq!(
        dock.get("mineffect"),
        Some(&plist::Value::String("genie".to_string()))
    );
}

/// The quiet pass reads the host's value as true, and the machine
/// holds false, so the plan pass that answers early reads the module's
/// result as changed, and the config raises its error. That pass is
/// thrown away, and the pass with no winners reads the result
/// unchanged, as a run with no early answers does: the config plans
/// and applies, and each line it prints appears once.
#[test]
fn a_config_a_wrong_winner_would_make_fail_plans_and_applies() {
    let home = overriding(WOULD_FAIL, PRESENT_HOST, false);
    set_autohide(home.path(), false);
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
    assert_eq!(stderr(&plan), "");
    assert_eq!(stdout(&plan).matches("before").count(), 1);
    assert_eq!(stdout(&plan).matches("after").count(), 1);
    let apply = apply_output(home.path(), &[]);
    assert_eq!(apply.status.code(), Some(0), "{}", stderr(&apply));
    assert_eq!(stderr(&apply), "");
    assert_eq!(autohide(home.path()), Some(false));
}

/// The config fails in every plan pass. The pass that answered the
/// module's Dock key early fails, and so does the pass with no winners.
/// The error and its text are the second pass's, once, and the line
/// the config printed before it appears once.
#[test]
fn a_broken_config_with_an_early_answer_fails_after_two_plan_passes() {
    let home = overriding(BROKEN, "niwa.dock { autohide = false }\n", false);
    write(home.path(), "modules/kinds.luau", COUNT_KIND);
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(1));
    let error = stderr(&plan);
    assert_eq!(
        error.matches("the config failed to load").count(),
        1,
        "{error}"
    );
    assert!(error.contains("broken"), "{error}");
    assert_eq!(stdout(&plan), "loaded\n");
    assert_eq!(logged(home.path(), "count.log"), 2);
}

/// The quiet pass names the host's winner of a key no module declares,
/// so nothing is answered early, and a plan pass that fails is final
/// at once. The line the config printed before the error appears once.
#[test]
fn a_broken_config_with_no_early_answer_plans_once() {
    let home = overriding(BROKEN, "niwa.dock { tilesize = 48 }\n", false);
    write(home.path(), "modules/kinds.luau", COUNT_KIND);
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(1));
    assert_eq!(stdout(&plan), "loaded\n");
    assert_eq!(logged(home.path(), "count.log"), 1);
}

/// A flag the init sets between the module and the host file, for a
/// custom check that reads Lua state.
const STATE: &str = "local st = { ready = false }\n\
     return {\n  set = function() st.ready = true end,\n  ready = function() return st.ready end,\n}\n";

/// The early answer runs the custom check with the host's spec at the
/// module's place, where the flag the init sets later is still unset,
/// and the check raises an error there. The pass tried an early answer,
/// so the error is not final: the pass with no winners runs each check
/// where its own declaration stands, and the config plans. The stub
/// logs each check, two per plan pass.
#[test]
fn an_error_in_an_early_answer_plans_again_without_winners() {
    let home = home(
        "local thing = require(\"@self/modules/kinds\")\nthing { name = \"t\", value = \"module\" }\n",
        "require(\"@self/modules/state\").set()\n",
        "local thing = require(\"@self/modules/kinds\")\nthing { name = \"t\", value = \"host\" }\n",
    );
    write(
        home.path(),
        "modules/kinds.luau",
        "local niwa = require(\"@niwa\")\nlocal st = require(\"@self/modules/state\")\n\
         return niwa.resource(\"probe.thing\", {\n\
           check = function(h, s)\n\
             h.exec(\"count \" .. s.value)\n\
             if s.value == \"host\" and not st.ready() then error(\"not ready\") end\n\
             return false\n\
           end,\n\
           apply = function(h, s) end,\n\
           describe = function(s) return \"thing \" .. s.value end,\n\
           reverse = false,\n\
         })\n",
    );
    write(home.path(), "modules/state.luau", STATE);
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
    assert_eq!(
        std::fs::read_to_string(home.path().join("count.log")).unwrap(),
        "module\nhost\nmodule\nhost\n"
    );
}

/// `privileged` on `niwa.run` is not part of the spec. The host's run
/// is privileged only when a file it declares reads unchanged, or only
/// when it reads changed, so the quiet pass and the plan pass disagree
/// about it. Under `--no-privileged` the module's early answer then
/// differs from what the host's own run gets in the same pass, the pass
/// is thrown away, and the pass with no winners answers the module with
/// its own verdict, as c112137 does: the branch behind it is taken on
/// the first apply in both shapes. The custom check logs one line per
/// plan pass and one for the execute pass.
#[test]
fn a_privileged_flag_the_quiet_pass_reads_wrong_plans_again() {
    for privileged in ["not s.changed", "s.changed"] {
        let home = overriding(
            &format!(
                "{THING}local r = niwa.run('echo ran >>\"$HOME/runs.log\"; /usr/bin/touch \"$HOME/x\"', \
                 {{ creates = \"~/x\" }})\n\
                 if r.changed then niwa.file(\"~/.branched\", {{ content = \"x\" }}) end\n"
            ),
            &format!(
                "local s = niwa.file(\"~/.seen\", {{ content = \"x\" }})\n\
                 niwa.run('echo ran >>\"$HOME/runs.log\"; /usr/bin/touch \"$HOME/x\"', \
                 {{ creates = \"~/x\", timeout = \"1m\", privileged = {privileged} }})\n"
            ),
            false,
        );
        write(home.path(), "modules/kinds.luau", COUNT_KIND);
        applied_with(home.path(), &["--no-privileged"]);
        assert!(home.path().join(".branched").is_file(), "{privileged}");
        assert_eq!(logged(home.path(), "count.log"), 3, "{privileged}");
    }
}

/// A custom check that reads Lua state the init sets between the
/// module and the host file. At the module's place the host's spec
/// reads in sync; at the host's place it reads a change. The early
/// answer differs from the host's own verdict in the same pass, so the
/// pass is thrown away, and the module's own verdict answers, as in
/// c112137: the command behind it does not run, and the host's value
/// lands. The check logs each spec it reads once per plan pass.
#[test]
fn an_early_answer_the_winner_does_not_get_plans_again() {
    let home = home(
        &format!(
            "local thing = require(\"@self/modules/kinds\")\n\
             local r = thing {{ name = \"t\", value = \"module\" }}\n\
             if r.changed then niwa.run({RAN}) end\n"
        ),
        "require(\"@self/modules/state\").set()\n",
        "local thing = require(\"@self/modules/kinds\")\nthing { name = \"t\", value = \"host\" }\n",
    );
    write(
        home.path(),
        "modules/kinds.luau",
        "local niwa = require(\"@niwa\")\nlocal st = require(\"@self/modules/state\")\n\
         return niwa.resource(\"probe.thing\", {\n\
           check = function(h, s)\n\
             h.exec(\"count \" .. s.value)\n\
             if not st.ready() then return true end\n\
             return h.exec(\"/bin/cat \\\"$HOME/thing\\\" 2>/dev/null\").stdout == s.value\n\
           end,\n\
           apply = function(h, s) h.exec(\"printf %s \" .. s.value .. \" >\\\"$HOME/thing\\\"\") end,\n\
           describe = function(s) return \"thing \" .. s.value end,\n\
           reverse = false,\n\
         })\n",
    );
    write(home.path(), "modules/state.luau", STATE);
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
    assert_eq!(
        std::fs::read_to_string(home.path().join("count.log")).unwrap(),
        "module\nhost\nmodule\nhost\n"
    );
    applied(home.path());
    assert_eq!(runs(home.path()), 0);
    assert_eq!(
        std::fs::read_to_string(home.path().join("thing")).unwrap(),
        "host"
    );
}

/// The module declares the key only when a formula's `version` reads,
/// which is nil in every plan pass and the installed version in the
/// execute pass. The plan pass sees only the host's declaration; the
/// execute pass makes the module's too, with another value. It writes
/// nothing: one journal step, the host's value, and an apply that
/// counts the one change that lands.
#[test]
fn a_declaration_only_the_execute_pass_makes_writes_nothing() {
    let home = overriding(
        "local j = niwa.brew.formula \"jq\"\nif j.version then niwa.dock { autohide = true } end\n",
        "niwa.dock { autohide = false }\n",
        false,
    );
    let cellar = home.path().join("brew/Cellar/jq/1.7");
    std::fs::create_dir_all(&cellar).unwrap();
    std::fs::write(cellar.join("INSTALL_RECEIPT.json"), "{}").unwrap();
    let plan = stdout(&with_stubs(home.path(), &["plan"]));
    assert!(plan.contains("2 checked · 1 would change"), "{plan}");
    let apply = applied(home.path());
    assert!(apply.contains("2 checked · 1 changed"), "{apply}");
    assert_eq!(autohide_writes(home.path()), 1);
    assert_eq!(autohide(home.path()), Some(false));
}

/// A module that prints `lines` numbered lines of 1023 characters, so
/// each line is 1024 bytes with its newline, and then declares the
/// Dock key the host file overrides.
fn printing(lines: usize) -> String {
    format!(
        "{THING}for i = 1, {lines} do print(string.format(\"%04d\", i) .. string.rep(\"x\", 1019)) end\n\
         niwa.dock {{ autohide = true }}\n"
    )
}

/// The numbers of the printed lines in `output`, in the order they
/// appear.
fn printed_numbers(output: &str) -> Vec<usize> {
    output
        .lines()
        .filter(|line| line.len() == 1023)
        .filter_map(|line| line.get(..4)?.parse().ok())
        .collect()
}

/// A plan pass holds at most 1 MiB of what the config prints. A config
/// that prints more is planned again with no winners, which prints as
/// it goes: every line once, in order, after two plan passes. A config
/// that prints exactly 1 MiB keeps its early answer and plans once.
#[test]
fn a_pass_that_prints_past_the_cap_plans_again_without_winners() {
    for (lines, passes) in [(1025, 2), (1024, 1)] {
        let home = overriding(&printing(lines), "niwa.dock { autohide = false }\n", false);
        write(home.path(), "modules/kinds.luau", COUNT_KIND);
        let plan = with_stubs(home.path(), &["plan"]);
        assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
        assert_eq!(
            printed_numbers(&stdout(&plan)),
            (1..=lines).collect::<Vec<_>>()
        );
        assert_eq!(logged(home.path(), "count.log"), passes, "{lines} lines");
    }
}

/// One `print` of 3 MiB passes the cap in a single call: the hold lets
/// it go without copying it, and the config plans again with no
/// winners. Every byte is printed once, after the line before it.
/// A line longer than the C library's output buffer can have niwa's
/// own screen lines land inside it, with the hold or without.
#[test]
fn one_print_past_the_cap_plans_again_and_prints_once() {
    let home = overriding(
        &format!(
            "{THING}print(\"head\")\nprint(string.rep(\"y\", 3 * 1024 * 1024))\n\
             niwa.dock {{ autohide = true }}\n"
        ),
        "niwa.dock { autohide = false }\n",
        false,
    );
    write(home.path(), "modules/kinds.luau", COUNT_KIND);
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
    let out = stdout(&plan);
    assert_eq!(out.matches("head\n").count(), 1);
    assert!(out.contains("head\nyy"));
    assert_eq!(out.matches('y').count(), 3 * 1024 * 1024);
    assert_eq!(logged(home.path(), "count.log"), 2);
}

/// A host file that overrides nothing names no winner: the plan pass
/// holds nothing, prints as it goes, and plans once, however much the
/// config prints.
#[test]
fn a_host_file_that_overrides_nothing_plans_once_whatever_it_prints() {
    let home = overriding(&printing(2048), "niwa.dock { tilesize = 48 }\n", false);
    write(home.path(), "modules/kinds.luau", COUNT_KIND);
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
    assert_eq!(
        printed_numbers(&stdout(&plan)),
        (1..=2048).collect::<Vec<_>>()
    );
    assert_eq!(logged(home.path(), "count.log"), 1);
}

/// A value whose `__tostring` raises an error stops `print` after the
/// values before it. The held bytes are what the built-in `print`
/// writes: caught, the next line continues the partial one. A partial
/// line nothing follows gains a newline when it is printed: a known
/// limit, where the built-in `print` leaves it without one.
#[test]
fn a_print_that_fails_partway_holds_what_the_built_in_writes() {
    const BAD: &str =
        "local bad = setmetatable({}, { __tostring = function() error(\"no text\") end })\n";
    let home = overriding(
        &format!("{BAD}pcall(print, \"a\", bad)\nprint(\"b\")\nniwa.dock {{ autohide = true }}\n"),
        "niwa.dock { autohide = false }\n",
        false,
    );
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(2), "{}", stderr(&plan));
    assert!(stdout(&plan).ends_with("\nab\n"), "{}", stdout(&plan));

    let home = overriding(
        &format!("{BAD}print(\"a\", bad)\nniwa.dock {{ autohide = true }}\n"),
        "niwa.dock { autohide = false }\n",
        false,
    );
    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(1));
    assert!(stderr(&plan).contains("no text"), "{}", stderr(&plan));
    assert_eq!(stdout(&plan), "a\n");
}

/// The config catches with `pcall` the error the early answer raises:
/// the host's spec fails its check at the module's place. The pass
/// that began the answer and did not reach it is thrown away, and the
/// config plans again without winners, as with an error it does not
/// catch. Plan and apply then take one branch, as at c112137.
#[test]
fn an_early_answer_error_the_config_catches_plans_again_without_winners() {
    let home = home(
        "local thing = require(\"@self/modules/kinds\")\n\
         local ok = pcall(thing, { name = \"t\", value = \"module\" })\n\
         niwa.file(\"~/.ok-\" .. tostring(ok), { content = \"x\" })\n",
        "require(\"@self/modules/state\").set()\n",
        "local thing = require(\"@self/modules/kinds\")\nthing { name = \"t\", value = \"host\" }\n",
    );
    write(
        home.path(),
        "modules/kinds.luau",
        "local niwa = require(\"@niwa\")\nlocal st = require(\"@self/modules/state\")\n\
         return niwa.resource(\"probe.thing\", {\n\
           check = function(h, s)\n\
             if s.value == \"host\" and not st.ready() then error(\"not ready\") end\n\
             return false\n\
           end,\n\
           apply = function(h, s) end,\n\
           describe = function(s) return \"thing \" .. s.value end,\n\
           reverse = false,\n\
         })\n",
    );
    write(home.path(), "modules/state.luau", STATE);
    let plan = stdout(&with_stubs(home.path(), &["plan"]));
    assert!(plan.contains("~/.ok-true"), "{plan}");
    assert!(!plan.contains("~/.ok-false"), "{plan}");
    applied(home.path());
    assert_eq!(made(home.path(), ".ok-"), [".ok-true"]);
    let after = stdout(&with_stubs(home.path(), &["plan"]));
    assert!(!after.contains("~/.ok-"), "{after}");
}

/// The h1 shape under `--only` the module: the module declares the key
/// only in the execute pass, and the host file wins it. The host's
/// unit is out of scope, so its declaration is held, and the module's
/// is held as the plan winner's loser: the key is not written, and the
/// module's result reads that nothing moved, as rule 6 says.
#[test]
fn only_the_module_holds_a_declaration_only_the_execute_pass_makes() {
    let home = overriding(
        "niwa.file(\"~/.m\", { content = \"x\" })\n\
         local j = niwa.brew.formula \"jq\"\n\
         if j.version then\n  local d = niwa.dock { autohide = true }\n  \
         niwa.file(\"~/.d-\" .. tostring(d.changed), { content = \"x\" })\nend\n",
        "niwa.dock { autohide = false }\n",
        false,
    );
    let cellar = home.path().join("brew/Cellar/jq/1.7");
    std::fs::create_dir_all(&cellar).unwrap();
    std::fs::write(cellar.join("INSTALL_RECEIPT.json"), "{}").unwrap();
    let apply = applied_with(home.path(), &["--only", "desktop"]);
    assert!(apply.contains("2 checked · 2 changed"), "{apply}");
    assert!(!apply.contains("autohide"), "{apply}");
    assert_eq!(autohide(home.path()), None);
    assert_eq!(autohide_writes(home.path()), 0);
    assert_eq!(made(home.path(), ".d-"), [".d-false"]);
    assert!(home.path().join(".m").is_file());
}

/// The peak resident size, in bytes, of one `niwa plan` in `home`, read
/// from `/usr/bin/time -l`. What the config prints goes nowhere.
fn plan_peak(home: &Path) -> u64 {
    let output = std::process::Command::new("/usr/bin/time")
        .args([
            "-l",
            "/usr/bin/perl",
            "-e",
            "alarm shift; exec @ARGV or die \"exec: $!\"",
            "--",
            "60",
        ])
        .arg(env!("CARGO_BIN_EXE_niwa"))
        .arg("plan")
        .env_clear()
        .env("HOME", home)
        .env("NIWA_MANAGED_PREFS", home.join("managed"))
        .env("HOMEBREW_PREFIX", home.join("brew"))
        .env("PATH", home.join("bin"))
        .envs(common::coverage_env())
        .stdout(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    stderr(&output)
        .lines()
        .find(|line| line.contains("maximum resident set size"))
        .and_then(|line| line.split_whitespace().next()?.parse().ok())
        .unwrap()
}

/// One `print` of 100 MiB, with a host override, so the plan pass holds
/// what the config prints, and with a host file that overrides
/// nothing, so it does not. The hold checks the cap before it copies,
/// so the two peaks are close.
#[test]
fn one_large_print_costs_the_hold_no_copy() {
    let module = "print(string.rep(\"x\", 100 * 1024 * 1024))\nniwa.dock { autohide = true }\n";
    let held = plan_peak(overriding(module, "niwa.dock { autohide = false }\n", false).path());
    let plain = plan_peak(overriding(module, "", false).path());
    // The plain peak is about 110 MB: the 100 MiB Lua string and the
    // runtime. The hold may add at most its cap, 1 MiB, a ratio near
    // 1.0. A copy of the printed text adds its 100 MiB again, a ratio
    // near 1.9. A bound of 1.4 sits between them with room for noise
    // in either.
    assert!(held * 10 < plain * 14, "held {held} plain {plain}");
}

/// A module whose every declaration the host file overrides with
/// another value is still a unit `--only` can name. The scoped plan
/// holds nothing of it, so the apply has nothing to do: it writes no
/// key and no journal step, and the execute pass does not run, so the
/// line the config prints appears once.
#[test]
fn only_a_module_the_host_overrides_whole_has_nothing_to_do() {
    let home = overriding(
        "print(\"config ran\")\nniwa.dock { autohide = true }\n",
        "niwa.dock { autohide = false }\n",
        false,
    );
    let output = apply_output(home.path(), &["--only", "desktop"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let screen = stdout(&output);
    assert!(screen.contains("0 resources · nothing to do"), "{screen}");
    assert_eq!(screen.matches("config ran").count(), 1, "{screen}");
    assert_eq!(autohide(home.path()), None);
    assert_eq!(autohide_writes(home.path()), 0);
}

/// The same module with one item of its own: under `--only` that item
/// lands, and the key the host file wins is not written.
#[test]
fn only_a_module_the_host_overrides_in_part_applies_its_own_item() {
    let home = overriding(
        "niwa.dock { autohide = true }\nniwa.file(\"~/.mine\", { content = \"x\" })\n",
        "niwa.dock { autohide = false }\n",
        false,
    );
    applied_with(home.path(), &["--only", "desktop"]);
    assert!(home.path().join(".mine").is_file());
    assert_eq!(autohide(home.path()), None);
    assert_eq!(autohide_writes(home.path()), 0);
}

/// A name no unit answers to is still refused.
#[test]
fn only_a_name_nothing_answers_to_is_refused() {
    let home = overriding(
        "niwa.dock { autohide = true }\n",
        "niwa.dock { autohide = false }\n",
        false,
    );
    let output = apply_output(home.path(), &["--only", "zz"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "applying --only zz failed\n  no module or host has that name\n"
    );
    assert_eq!(autohide(home.path()), None);
}
