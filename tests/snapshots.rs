//! Screen snapshots. The interface is part of the contract: these
//! lock the exact bytes each screen produces, piped and colored, and
//! a degraded screen is a red gate.

#![allow(
    clippy::unwrap_used,
    reason = "this is a test crate; tests panic loudly by design"
)]

mod common;
use std::path::Path;

struct Run {
    stdout: String,
    stderr: String,
    code: i32,
}

fn niwa(home: &Path, args: &[&str], force_color: bool) -> Run {
    let mut command = common::command(home);
    command.args(args);
    if force_color {
        command.env("FORCE_COLOR", "1");
    }
    let output = command.output().unwrap();
    let redact = |raw: &[u8]| {
        String::from_utf8(raw.to_vec())
            .unwrap()
            .replace(&home.display().to_string(), "[home]")
    };
    Run {
        stdout: redact(&output.stdout),
        stderr: redact(&output.stderr),
        code: output.status.code().unwrap(),
    }
}

use common::write;

/// A small config with pending file and defaults work.
fn pending_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    write(home.path(), "files/zshrc", "export EDITOR=nvim\n");
    write(
        home.path(),
        "modules/shell.luau",
        "local niwa = require(\"@niwa\")\nniwa.file(\"~/.zshrc\", { source = \"@self/files/zshrc\" })\n",
    );
    write(
        home.path(),
        "modules/desktop.luau",
        "local niwa = require(\"@niwa\")\nniwa.dock { autohide = true, tilesize = 48 }\n",
    );
    write(
        home.path(),
        "init.luau",
        "require(\"@self/modules/shell\")\nrequire(\"@self/modules/desktop\")\n",
    );
    // The dock plist disagrees on autohide and already agrees on
    // tilesize, so the plan shows one change and one create.
    let preferences = home.path().join("Library/Preferences");
    std::fs::create_dir_all(&preferences).unwrap();
    std::fs::write(
        preferences.join("com.apple.dock.plist"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>autohide</key><false/>\n\
         <key>tilesize</key><integer>48</integer>\n\
         </dict></plist>\n",
    )
    .unwrap();
    home
}

/// The config the design's overview opens with: familiar command-line
/// tools and apps, a couple of macOS preferences, and a dotfile.
/// The text is the documentation site's own excerpt, byte for byte.
/// The sandbox brew prefix holds no Cellar or Caskroom, so every package
/// reads as absent; a plan reads receipts and never invokes brew.
fn mixed_pending_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    write(home.path(), "files/zshrc", "export EDITOR=code\n");
    write(
        home.path(),
        "init.luau",
        r#"--!strict
local niwa = require("@niwa")

niwa.brew.formula { "git", "jq", "ripgrep" }
niwa.brew.cask { "firefox", "visual-studio-code" }

niwa.dock { autohide = true, tilesize = 48 }
niwa.finder { show_hidden = true, default_view = "list" }

niwa.file("~/.zshrc", { source = "@self/files/zshrc" })
"#,
    );
    // The dock plist disagrees on autohide and already agrees on
    // tilesize, so only autohide appears while both values are checked.
    let preferences = home.path().join("Library/Preferences");
    std::fs::create_dir_all(&preferences).unwrap();
    std::fs::write(
        preferences.join("com.apple.dock.plist"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>autohide</key><false/>\n\
         <key>tilesize</key><integer>48</integer>\n\
         </dict></plist>\n",
    )
    .unwrap();
    home
}

#[test]
fn the_plan_screen_groups_by_module() {
    let home = pending_home();
    let run = niwa(home.path(), &["plan"], false);
    assert_eq!(run.code, 2, "{}", run.stderr);
    insta::assert_snapshot!("plan_pending_piped", run.stdout);
}

#[test]
fn the_plan_screen_wears_marks_and_color_on_a_terminal() {
    let home = pending_home();
    let run = niwa(home.path(), &["plan"], true);
    assert_eq!(run.code, 2, "{}", run.stderr);
    insta::assert_snapshot!("plan_pending_color", run.stdout);
}

#[test]
fn the_plan_screen_holds_every_kind_the_surface_declares() {
    let home = mixed_pending_home();
    let run = niwa(home.path(), &["plan"], false);
    assert_eq!(run.code, 2, "{}", run.stderr);
    insta::assert_snapshot!("plan_mixed_pending_piped", run.stdout);
}

#[test]
fn the_mixed_plan_wears_marks_and_color_on_a_terminal() {
    let home = mixed_pending_home();
    let run = niwa(home.path(), &["plan"], true);
    assert_eq!(run.code, 2, "{}", run.stderr);
    insta::assert_snapshot!("plan_mixed_pending_color", run.stdout);
}

#[test]
fn the_converged_plan_is_one_line() {
    let home = pending_home();
    // Make both declarations true: the file with the source bytes,
    // the dock plist with both keys as declared.
    std::fs::write(home.path().join(".zshrc"), "export EDITOR=nvim\n").unwrap();
    std::fs::write(
        home.path().join("Library/Preferences/com.apple.dock.plist"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>autohide</key><true/>\n\
         <key>tilesize</key><integer>48</integer>\n\
         </dict></plist>\n",
    )
    .unwrap();
    let run = niwa(home.path(), &["plan"], false);
    assert_eq!(run.code, 0, "{}", run.stderr);
    insta::assert_snapshot!("plan_converged_piped", run.stdout);
}

#[test]
fn the_apply_screen_shows_the_work_then_the_summary() {
    let home = pending_home();
    let run = niwa(home.path(), &["apply", "--yes"], false);
    assert_eq!(run.code, 0, "{}", run.stderr);
    insta::with_settings!({filters => vec![(r"\d+\.\d+s", "[t]")]}, {
        insta::assert_snapshot!("apply_pending_piped", run.stdout);
    });
}

/// One privileged step and nothing else. The waiting block counts it
/// and the closing note reports it skipped, and both must read "1 step
/// needs … and was left as it is" — the singular the plural screens
/// (no-privileged-skip, privileged-prompt-once) do not exercise.
fn one_privileged_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        r#"local niwa = require("@niwa")
local rooted = niwa.resource("test.rooted", {
    check = function() return false end,
    apply = function() end,
    reverse = false,
    describe = function(spec) return "rooted " .. spec.name end,
    privileged = true,
})
rooted { name = "deep" }
"#,
    );
    home
}

#[test]
fn the_privileged_lines_agree_when_one_step_is_skipped() {
    let home = one_privileged_home();
    let run = niwa(home.path(), &["apply", "--yes", "--no-privileged"], false);
    assert_eq!(run.code, 0, "{}", run.stderr);
    insta::with_settings!({filters => vec![(r"\d+\.\d+s", "[t]")]}, {
        insta::assert_snapshot!("apply_one_privileged_skipped_piped", run.stdout);
    });
}

#[test]
fn the_protected_screen_offers_a_force_the_shell_cannot_rewrite() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        "local niwa = require(\"@niwa\")\nniwa.file(\"~/.prot-a\", { content = \"niwa a\\n\" })\n",
    );
    std::fs::write(home.path().join(".prot-a"), "hand a\n").unwrap();
    let run = niwa(home.path(), &["apply", "--yes", "--dirty"], false);
    assert_eq!(run.code, 0, "{}", run.stderr);
    insta::with_settings!({filters => vec![(r"\d+\.\d+s", "[t]")]}, {
        insta::assert_snapshot!("apply_protected_piped", run.stdout);
    });
}

#[test]
fn the_conflict_screen_names_both_locations() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "modules/a.luau",
        "local niwa = require(\"@niwa\")\nniwa.dock { autohide = true }\n",
    );
    write(
        home.path(),
        "modules/b.luau",
        "local niwa = require(\"@niwa\")\nniwa.defaults(\"com.apple.dock\", { autohide = false })\n",
    );
    write(
        home.path(),
        "init.luau",
        "require(\"@self/modules/a\")\nrequire(\"@self/modules/b\")\n",
    );
    let run = niwa(home.path(), &["check"], false);
    assert_eq!(run.code, 1);
    insta::assert_snapshot!("check_conflict_piped", run.stderr);
}

#[test]
fn the_unguarded_run_error_names_the_guards() {
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        "local niwa = require(\"@niwa\")\nniwa.run(\"echo hi\")\n",
    );
    let run = niwa(home.path(), &["check"], false);
    assert_eq!(run.code, 1);
    // The trailing traceback carries VM frames; the message is the
    // contract. Keep the first lines.
    let head: String = run
        .stderr
        .lines()
        .take_while(|line| !line.contains("stack traceback"))
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!("check_unguarded_piped", head);
}

#[test]
fn the_missing_config_error_says_where_to_start() {
    let home = tempfile::tempdir().unwrap();
    let run = niwa(home.path(), &["check"], false);
    assert_eq!(run.code, 1);
    insta::assert_snapshot!("check_missing_config_piped", run.stderr);
}

#[test]
fn the_dashboard_screen_answers_in_one_look() {
    let home = pending_home();
    let run = niwa(home.path(), &[], false);
    assert_eq!(run.code, 0);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn the_machines_screen_reads_the_fleet_from_stamps() {
    // The screen pads each age to a column, so an age that grows a
    // digit moves the rest of its row. Stamps a fixed distance behind
    // the clock hold every age, and every row, to the same bytes on
    // any day.
    let weeks_ago = |weeks: i64| {
        jiff::Timestamp::now()
            .checked_sub(jiff::SignedDuration::from_hours(weeks * 7 * 24))
            .unwrap()
    };
    let home = tempfile::tempdir().unwrap();
    write(
        home.path(),
        "init.luau",
        "local niwa = require(\"@niwa\")\nniwa.dock { autohide = true }\n",
    );
    write(
        home.path(),
        "state/laptop.toml",
        &format!(
            "machine_id = \"AAAA-1111\"\nname = \"laptop\"\napplied = \"{}\"\nniwa = \"0.1.0\"\nresources = 12\n",
            weeks_ago(3)
        ),
    );
    write(
        home.path(),
        "state/workbox.toml",
        &format!(
            "machine_id = \"BBBB-2222\"\nname = \"workbox\"\napplied = \"{}\"\nniwa = \"0.1.0\"\nresources = 40\ntags = [\"work\"]\n",
            weeks_ago(9)
        ),
    );
    let run = niwa(home.path(), &["machines"], false);
    assert_eq!(run.code, 0);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn the_explain_screen_prints_the_model_for_one_resource() {
    let home = pending_home();
    let run = niwa(home.path(), &["explain", "dock.autohide"], false);
    assert_eq!(run.code, 0);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn the_pull_screen_stages_an_unmanaged_package() {
    let home = pending_home();
    let brew = home.path().join("brew/Cellar/jq/1.7.1");
    std::fs::create_dir_all(&brew).unwrap();
    std::fs::write(
        brew.join("INSTALL_RECEIPT.json"),
        "{\"installed_on_request\":true}",
    )
    .unwrap();
    let output = common::niwa(home.path(), &[], &["pull", "--all"]);
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout)
        .unwrap()
        .replace(&home.path().display().to_string(), "[home]");
    insta::assert_snapshot!(stdout);
}
