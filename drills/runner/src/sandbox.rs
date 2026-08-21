//! The throwaway machine one scenario runs on.
//!
//! Nothing here may reach the developer's machine. Every command a
//! scenario runs is built here, and the build clears the environment
//! first, so no stray variable can point a tool at the real home.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

use crate::contract::Contracts;
use crate::inventory::Behaving;

pub struct Sandbox {
    root: TempDir,
    home: PathBuf,
    /// The environment the contracts ask every niwa on this machine to
    /// run under.
    knobs: Vec<(String, String)>,
}

impl Sandbox {
    /// A home, a bin holding the tools the contracts cover, and the
    /// directories niwa's environment variables point at.
    pub fn new(id: &str, contracts: &Contracts, behaviors: Vec<Behaving>) -> Result<Self, String> {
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
        contracts.plant(root.path(), behaviors)?;
        Ok(Self {
            root,
            home,
            knobs: contracts
                .knobs()
                .map(|knob| (knob.name.clone(), knob.value.clone()))
                .collect(),
        })
    }

    /// The step the machine is on. The shim reads this file per
    /// invocation, so a behavior's window is a range of steps and
    /// healing is the window ending.
    pub fn at_step(&self, number: usize) -> Result<(), String> {
        std::fs::write(self.control().join("step"), number.to_string())
            .map_err(|error| format!("the step was not written: {error}"))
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

    /// Where the shims read the contracts and write what they did.
    pub fn control(&self) -> PathBuf {
        self.root.path().join("drill")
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
            // niwa never reads this; the shims do. A shell resolves a
            // bare name and passes that bare name on, so a tool a
            // user command reaches has no directory to find the
            // machine's control directory beside.
            .env("NIWA_DRILL_DIR", root.join("drill"))
            // A pty makes niwa take the terminal path. NO_COLOR keeps
            // the marks and the layout and drops the escape codes, so
            // a snapshot holds what a person sees.
            .env("NO_COLOR", "1")
            .env("LLVM_PROFILE_FILE", self.profile());
        // The clocks a scenario cannot wait out. drills/contracts/
        // knobs.luau names them and the niwa code that reads them.
        for (name, value) in &self.knobs {
            command.env(name, value);
        }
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
