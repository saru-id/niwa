//! The API surface as `niwa check` sees it: identities, spec
//! validation, folding, conflicts, and the host hook, whose override
//! three tests also apply. Everything runs the real binary in a
//! throwaway home.

#![allow(
    clippy::unwrap_used,
    reason = "this is a test crate; tests panic loudly by design"
)]

mod common;
use common::{command, niwa as niwa_full, stderr, stdout, write};
use std::path::Path;
use std::process::Output;

fn niwa(home: &Path, args: &[&str]) -> Output {
    niwa_full(home, &[], args)
}

fn checks_clean(home: &Path) -> String {
    let output = niwa(home, &["check"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    stdout(&output)
}

fn check_fails(home: &Path) -> String {
    let output = niwa(home, &["check"]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    stderr(&output)
}

const PRELUDE: &str = "local niwa = require(\"@niwa\")\n";

fn config(body: &str) -> String {
    format!("{PRELUDE}{body}")
}

#[test]
fn the_whole_surface_declares_and_counts_distinct_identities() {
    let home = tempfile::tempdir().unwrap();
    write(home.path(), "files/zshrc", "export EDITOR=nvim\n");
    std::fs::create_dir_all(home.path().join(".config/niwa/files/nvim")).unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            r#"niwa.brew.formula { "fd", "ripgrep" }
niwa.brew.formula "fd" -- same identity, same spec: folds
niwa.brew.cask { "ghostty" }
niwa.brew.service "redis" -- the service implies the formula
niwa.mas.app { ["Things 3"] = 904280696 }
niwa.npm.global "@biomejs/biome"
niwa.mise.tool { node = "lts" }
niwa.github_release { repo = "jesseduffield/lazygit", bin = "lazygit" }
niwa.file("~/.zshrc", { source = "@self/files/zshrc" })
niwa.link("~/.config/nvim", { to = "@self/files/nvim" })
niwa.defaults("com.apple.dock", { autohide = true })
niwa.dock { tilesize = 48 }
niwa.finder { show_hidden = true }
niwa.hosts { ["dev.test"] = "127.0.0.1" }
niwa.login_shell "/bin/zsh"
niwa.hostname "box"
niwa.service { label = "dev.box.sync", program = { "/bin/true" }, interval = "15m" }
niwa.run("echo hi", { unless = false })
niwa.once("setup", function()
  niwa.run("echo once")
end)
niwa.permission { app = "Ghostty", needs = "accessibility" }
niwa.manual { "Sign in somewhere", open = "https://example.com" }
niwa.use("github:owner/repo@v1")
local tool = niwa.resource("my.tool", {
  check = function() return true end,
  apply = function() end,
  reverse = false,
  describe = function(spec) return spec.name end,
})
tool { name = "widget" }
"#,
        ),
    );
    let output = checks_clean(home.path());
    assert_eq!(
        output.lines().next(),
        Some("25 resources · config is valid")
    );
}

#[test]
fn a_directory_source_fans_out_per_file() {
    let home = tempfile::tempdir().unwrap();
    write(home.path(), "files/bin/one", "#!/bin/sh\n");
    write(home.path(), "files/bin/two", "#!/bin/sh\n");
    write(
        home.path(),
        "init.luau",
        &config("niwa.file(\"~/.local/bin/\", { source = \"@self/files/bin/\" })\n"),
    );
    let output = checks_clean(home.path());
    assert_eq!(output.lines().next(), Some("2 resources · config is valid"));
    assert!(
        output.contains(
            "file:~/.local/bin/one writes where code runs from (init.luau:2) · noted once"
        ),
        "{output}"
    );
    assert!(
        output.contains(
            "file:~/.local/bin/two writes where code runs from (init.luau:2) · noted once"
        ),
        "{output}"
    );
}

#[test]
fn two_modules_disagreeing_is_a_conflict_with_both_locations() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "modules/a.luau",
        &config("niwa.dock { autohide = true }\n"),
    );
    write(
        home.path(),
        "modules/b.luau",
        &config("niwa.defaults(\"com.apple.dock\", { autohide = false })\n"),
    );
    write(
        home.path(),
        "init.luau",
        "require(\"@self/modules/a\")\nrequire(\"@self/modules/b\")\n",
    );
    let err = check_fails(home.path());
    assert!(err.contains("conflict"), "{err}");
    assert!(err.contains("defaults:com.apple.dock:autohide"), "{err}");
    assert!(err.contains("modules/a.luau:2"), "{err}");
    assert!(err.contains("modules/b.luau:2"), "{err}");
}

#[test]
fn a_host_file_overriding_a_module_is_allowed() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("scutil"), "#!/bin/sh\necho testbox\n").unwrap();
    let mut permissions = std::fs::metadata(bin.join("scutil")).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    std::fs::set_permissions(bin.join("scutil"), permissions).unwrap();

    write(
        home.path(),
        "modules/desktop.luau",
        &config("niwa.dock { autohide = true }\n"),
    );
    write(
        home.path(),
        "hosts/testbox.luau",
        &config("niwa.dock { autohide = false }\n"),
    );
    write(
        home.path(),
        "init.luau",
        "local niwa = require(\"@niwa\")\nrequire(\"@self/modules/desktop\")\nniwa.host()\n",
    );

    let output = command(home.path())
        .arg("check")
        .env("PATH", &bin)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output).lines().next(),
        Some("1 resource · config is valid")
    );
}

/// A home whose module and host file both declare Dock keys, with a
/// stub `scutil` that names the machine `testbox` and a stub `killall`
/// that logs what it was asked to restart. With `pending`, a run whose
/// guard never holds keeps every apply's execute pass going, and that
/// pass meets the module's declaration before the host file's. The run
/// adds a line to `runs.log` each time, so a test can read that the
/// pass ran.
fn overriding(module: &str, host: &str, pending: bool) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    let restarts = home.path().join("killall.log");
    std::fs::create_dir_all(&bin).unwrap();
    for (tool, body) in [
        ("scutil", "echo testbox".to_string()),
        ("killall", format!("echo \"$*\" >>'{}'", restarts.display())),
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
        "niwa.run('echo ran >>\"$HOME/runs.log\"', { unless = false })\n"
    } else {
        ""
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
    let output = with_stubs(home, &["apply", "--yes", "--dirty"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    stdout(&output)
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

/// How many times the pending run ran.
fn runs(home: &Path) -> usize {
    std::fs::read_to_string(home.join("runs.log")).map_or(0, |log| log.lines().count())
}

fn dock_restarts(home: &Path) -> usize {
    std::fs::read_to_string(home.join("killall.log"))
        .unwrap()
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
    let dock =
        plist::Value::from_file(home.path().join("Library/Preferences/com.apple.dock.plist"))
            .unwrap();
    assert_eq!(
        dock.as_dictionary().unwrap().get("autohide"),
        Some(&plist::Value::Boolean(false))
    );
    assert_eq!(dock_restarts(home.path()), 1);
}

/// The execute pass leaves an overridden declaration as it stands, and
/// its result reads as the plan pass read it. A branch on that result
/// goes the same way in both passes, so the plan's promise is kept and
/// the next plan is empty.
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

    let plan = with_stubs(home.path(), &["plan"]);
    assert_eq!(plan.status.code(), Some(0), "{}", stdout(&plan));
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

#[test]
fn an_unguarded_run_is_rejected_with_the_three_guards() {
    let home = tempfile::tempdir().unwrap();
    write(home.path(), "init.luau", &config("niwa.run(\"echo hi\")\n"));
    let err = check_fails(home.path());
    assert!(err.contains("init.luau:2"), "{err}");
    assert!(err.contains("unless"), "{err}");
    assert!(err.contains("only_if"), "{err}");
    assert!(err.contains("creates"), "{err}");
}

#[test]
fn a_target_walking_out_of_home_is_refused() {
    for target in ["~/../outside", "~/a/../../outside", "/tmp/../etc/hosts2"] {
        let home = tempfile::tempdir().unwrap();
        write(
            home.path(),
            "init.luau",
            &config(&format!("niwa.file(\"{target}\", {{ content = \"x\" }})\n")),
        );
        let err = check_fails(home.path());
        assert!(err.contains(".."), "{target}: {err}");
    }
}

#[test]
fn a_dock_app_list_beyond_empty_is_refused_plainly() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.dock { apps = { \"Ghostty\" } }\n"),
    );
    let err = check_fails(home.path());
    assert!(err.contains("apps"), "{err}");
    assert!(err.contains("empty"), "{err}");

    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.dock { apps = {} }\n"),
    );
    checks_clean(home.path());
}

#[test]
fn spec_errors_name_the_resource_the_field_and_the_place() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.dock { tilesize = \"large\" }\n"),
    );
    let err = check_fails(home.path());
    assert!(err.contains("init.luau:2"), "{err}");
    assert!(err.contains("niwa.dock"), "{err}");
    assert!(err.contains("tilesize"), "{err}");
    assert!(err.contains("integer"), "{err}");
    assert!(err.contains("string"), "{err}");
}

#[test]
fn unknown_fields_are_rejected_with_the_known_ones() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.dock { magnify = true }\n"),
    );
    let err = check_fails(home.path());
    assert!(err.contains("unknown field `magnify`"), "{err}");
    assert!(err.contains("autohide"), "{err}");
}

#[test]
fn enums_reject_the_fifth_value() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.dock { minimize_effect = \"warp\" }\n"),
    );
    let err = check_fails(home.path());
    assert!(err.contains("genie"), "{err}");
    assert!(err.contains("warp"), "{err}");
}

#[test]
fn a_file_needs_exactly_one_of_source_and_content() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.file(\"~/.zshrc\", {})\n"),
    );
    let err = check_fails(home.path());
    assert!(err.contains("source"), "{err}");
    assert!(err.contains("content"), "{err}");
}

#[test]
fn a_missing_file_source_fails_the_check() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.file(\"~/.zshrc\", { source = \"@self/files/zshrc\" })\n"),
    );
    let err = check_fails(home.path());
    assert!(err.contains("files that do not exist"), "{err}");
    assert!(err.contains("@self/files/zshrc"), "{err}");
    assert!(err.contains("init.luau:2"), "{err}");
}

#[test]
fn a_service_declares_exactly_one_schedule() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            "niwa.service { label = \"dev.x.y\", program = { \"/bin/true\" }, interval = \"15m\", keepalive = true }\n",
        ),
    );
    let err = check_fails(home.path());
    assert!(err.contains("exactly one schedule"), "{err}");
}

#[test]
fn an_unpinned_use_is_rejected_with_the_pinned_form() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.use(\"github:owner/repo\")\n"),
    );
    let err = check_fails(home.path());
    assert!(err.contains("pin a ref"), "{err}");
    assert!(err.contains("@v1"), "{err}");
}

#[test]
fn render_flows_into_file_content_and_validates_placeholders() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            r#"local token = niwa.secret("github-token")
niwa.file("~/.netrc", {
  content = niwa.render("login {user} password {token}", { user = "me", token = token }),
  mode = "600",
})
"#,
        ),
    );
    assert_eq!(
        checks_clean(home.path()).lines().next(),
        Some("1 resource · config is valid")
    );
}

#[test]
fn a_placeholder_without_a_value_is_rejected() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config("niwa.render(\"hello {name}\", {})\n"),
    );
    let err = check_fails(home.path());
    assert!(err.contains("{name}"), "{err}");
    assert!(err.contains("no value"), "{err}");
}

#[test]
fn a_custom_kind_must_state_its_reverse() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            "niwa.resource(\"my.tool\", { check = function() return true end, apply = function() end, describe = function() return \"\" end })\n",
        ),
    );
    let err = check_fails(home.path());
    assert!(err.contains("reverse"), "{err}");
    assert!(err.contains("irreversible"), "{err}");
}

#[test]
fn a_custom_kind_cannot_shadow_a_built_in() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            "niwa.resource(\"file\", { check = function() return true end, apply = function() end, reverse = false, describe = function() return \"\" end })\n",
        ),
    );
    let err = check_fails(home.path());
    assert!(err.contains("built-in"), "{err}");
}

#[test]
fn the_api_surface_is_exactly_the_documented_set() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            r#"local keys = {}
for key in pairs(niwa) do keys[#keys + 1] = key end
table.sort(keys)
assert(table.concat(keys, " ")
    == "brew command defaults dock exists file finder github_release home"
        .. " host hostname hosts link login_shell machine manual mas mise npm"
        .. " once permission render resource run secret service try use",
    table.concat(keys, " "))
"#,
        ),
    );
    checks_clean(home.path());
}

#[test]
fn a_user_function_passes_results_through_untouched() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            r#"local function tool(name)
  return niwa.brew.formula(name)
end
local result = tool("fd")
assert(table.isfrozen(result))
assert(result.changed == false)
assert(result.present == true)
"#,
        ),
    );
    checks_clean(home.path());
}

#[test]
fn facts_and_queries_answer_inside_the_config() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            r#"assert(type(niwa.machine.name) == "string")
assert(type(niwa.machine.arch) == "string")
assert(type(niwa.machine.tags) == "table")
assert(niwa.machine.tags.work == nil)
assert(type(niwa.home) == "string")
assert(niwa.exists("~/nothing-here") == false)
assert(niwa.command("niwa-not-a-command") == false)
assert(niwa.brew.prefix == niwa.home .. "/brew")
"#,
        ),
    );
    checks_clean(home.path());
}

#[test]
fn results_are_frozen_and_carry_the_stub_shape() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        &config(
            r#"local result = niwa.brew.formula "neovim"
assert(table.isfrozen(result))
assert(result.changed == false)
assert(result.present == true)
local list = niwa.brew.formula { "fd", "jq" }
assert(table.isfrozen(list))
assert(list[1].changed == false)
assert(list[2].present == true)
"#,
        ),
    );
    checks_clean(home.path());
}
