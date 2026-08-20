//! The throwaway machine one scenario runs on.
//!
//! Nothing here may reach the developer's machine. Every command a
//! scenario runs is built here, and the build clears the environment
//! first, so no stray variable can point a tool at the real home.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

pub struct Sandbox {
    root: TempDir,
    home: PathBuf,
}

impl Sandbox {
    /// A home, a bin holding the stubs, and the directories niwa's
    /// environment variables point at.
    pub fn new(id: &str) -> Result<Self, String> {
        let root = tempfile::Builder::new()
            .prefix(&format!("drill-{id}-"))
            .tempdir()
            .map_err(|error| format!("the sandbox was not built: {error}"))?;
        let home = root.path().join("home");
        for directory in [
            home.clone(),
            root.path().join("bin"),
            root.path().join("tmp"),
            root.path().join("managed"),
        ] {
            std::fs::create_dir_all(&directory)
                .map_err(|error| format!("the sandbox was not built: {error}"))?;
        }
        stub(&root.path().join("bin/scutil"), "drillhost")?;
        stub(&root.path().join("bin/tput"), "80")?;
        Ok(Self { root, home })
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Everything the environment points at sits under this: the
    /// temporary directory, the managed preferences, the package
    /// prefix. A snapshot may hold none of them.
    pub fn root(&self) -> &Path {
        self.root.path()
    }

    /// Leave the machine standing. A failure is worth reading in the
    /// state that produced it, so nothing is swept away first.
    pub fn keep(self) -> PathBuf {
        self.root.keep()
    }

    /// One niwa command, wired to this machine and nothing else.
    pub fn command(&self, niwa: &Path) -> Command {
        let root = self.root.path();
        let mut path = OsString::from(root.join("bin"));
        path.push(":/usr/bin:/bin");
        let mut command = Command::new(niwa);
        command
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", path)
            .env("TERM", "xterm-256color")
            .env("LANG", "en_US.UTF-8")
            .env("TMPDIR", root.join("tmp"))
            .env("NIWA_MANAGED_PREFS", root.join("managed"))
            .env("HOMEBREW_PREFIX", root.join("brew"))
            // A pty makes niwa take the terminal path. NO_COLOR keeps
            // the marks and the layout and drops the escape codes, so
            // a snapshot holds what a person sees.
            .env("NO_COLOR", "1")
            .env("LLVM_PROFILE_FILE", self.profile());
        command
    }

    /// Instrumented builds tell children where to write coverage
    /// profiles through this variable. Without it an instrumented
    /// child drops a `default_*.profraw` in the working directory, so
    /// a stray one is aimed at the sandbox instead.
    fn profile(&self) -> OsString {
        std::env::var_os("LLVM_PROFILE_FILE")
            .unwrap_or_else(|| OsString::from(self.root.path().join("%p-%m.profraw")))
    }
}

/// A tool that answers with one fixed word, first on the sandbox's
/// PATH so the real one is never reached.
///
/// `scutil` names the host: a stamp file must never carry the
/// developer machine's name, and every run must stamp the same.
/// `tput cols` reports the width niwa truncates rows against. rexpect
/// never sends TIOCSWINSZ, so the terminal is zero columns wide and
/// the real tput answers from whatever terminfo holds for TERM. The
/// stub takes that guess out of the snapshots.
fn stub(path: &Path, answer: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    let name = path.display();
    std::fs::write(path, format!("#!/bin/sh\necho \"{answer}\"\n"))
        .map_err(|error| format!("the stub {name} was not written: {error}"))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| format!("the stub {name} is not executable: {error}"))
}
