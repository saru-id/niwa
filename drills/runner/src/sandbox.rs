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
    /// A home, a bin holding the one stub, and the directories niwa's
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
            root.path().join("brew/Cellar"),
            root.path().join("brew/Caskroom"),
        ] {
            std::fs::create_dir_all(&directory)
                .map_err(|error| format!("the sandbox was not built: {error}"))?;
        }
        stub_host_name(&root.path().join("bin/scutil"))?;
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
            .env("LANG", "C.UTF-8")
            .env("TMPDIR", root.join("tmp"))
            .env("NIWA_MANAGED_PREFS", root.join("managed"))
            .env("HOMEBREW_PREFIX", root.join("brew"))
            // A pty makes niwa pick the terminal shape. NO_COLOR keeps
            // the marks and the layout and drops the escapes, and
            // COLUMNS pins the width niwa reads, so a row truncates
            // the same way on every machine.
            .env("NO_COLOR", "1")
            .env("COLUMNS", "80")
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

/// scutil answers with a fixed name, so a stamp file never carries
/// the developer machine's host name and every run stamps the same.
fn stub_host_name(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(path, "#!/bin/sh\necho \"drillhost\"\n")
        .map_err(|error| format!("the scutil stub was not written: {error}"))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| format!("the scutil stub is not executable: {error}"))
}
