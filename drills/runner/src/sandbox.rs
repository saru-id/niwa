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
use crate::inventory::{Behaving, KILL, TAKEN, WOUND_READY, WOUND_RELEASED};

pub struct Sandbox {
    root: TempDir,
    home: PathBuf,
    /// The binary this machine's verbs run, standing on the machine
    /// wherever it could be put there.
    niwa: PathBuf,
    /// The environment every command on this machine runs under, over
    /// and above the places it points at.
    knobs: Vec<(String, String)>,
}

impl Sandbox {
    /// A home, a bin holding the tools the contracts cover, and the
    /// directories niwa's environment variables point at.
    pub fn new(
        id: &str,
        contracts: &Contracts,
        behaviors: Vec<Behaving>,
        niwa: &Path,
        knobs: &[(String, String)],
    ) -> Result<Self, String> {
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
        let niwa = stand_in(&root.path().join("bin"), niwa)?;
        Ok(Self {
            root,
            home,
            niwa,
            // The scenario's own come last, so one that names a knob
            // every machine sets says what its machine sets it to.
            knobs: contracts
                .knobs()
                .filter_map(|knob| Some((knob.name.clone(), knob.value.clone()?)))
                .chain(knobs.iter().cloned())
                .collect(),
        })
    }

    /// The step the machine is on, and the call the step is killed
    /// after. The shim reads both per invocation, so a behavior
    /// covers one step and healing is that step passing.
    ///
    /// The wound is cleared before every step, including the one that
    /// arms it: the numbers a run's calls take are that run's own, so
    /// a step never counts from where the step before it stopped.
    pub fn at_step(&self, number: usize, kill: Option<u32>) -> Result<(), String> {
        let control = self.control();
        let unwound = |error: std::io::Error| format!("the wound was not cleared: {error}");
        for path in [WOUND_READY, WOUND_RELEASED, KILL] {
            match std::fs::remove_file(control.join(path)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(unwound(error)),
            }
        }
        match std::fs::remove_dir_all(control.join(TAKEN)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(unwound(error)),
        }
        if let Some(kill) = kill {
            std::fs::write(control.join(KILL), kill.to_string())
                .map_err(|error| format!("the wound was not armed: {error}"))?;
        }
        std::fs::write(control.join("step"), number.to_string())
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

    /// The binary this machine's verbs run.
    pub fn niwa(&self) -> &Path {
        &self.niwa
    }

    /// One niwa command, wired to this machine and nothing else.
    pub fn command(&self) -> Command {
        self.wired(Command::new(&self.niwa))
    }

    /// One command the scenario runs by its own hand.
    ///
    /// `NIWA_DRILL_HAND` is what tells the two apart afterwards. A
    /// shim this command reaches marks its ledger line, so
    /// `expect.calls` counts what niwa asked for and not what the
    /// scenario did to the machine around it.
    pub fn shell(&self, command: &str) -> Command {
        let mut spawned = Command::new("/bin/sh");
        spawned.arg("-c").arg(command);
        let mut spawned = self.wired(spawned);
        spawned.env("NIWA_DRILL_HAND", "1");
        spawned
    }

    /// The environment every command on this machine runs under.
    fn wired(&self, mut command: Command) -> Command {
        let root = self.root.path();
        let mut path = OsString::from(root.join("bin"));
        path.push(":/usr/bin:/bin");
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

/// The binary the scenarios drive, put on the machine's own PATH.
///
/// `niwa uninstall` removes the file `current_exe()` names, and the
/// developer's build is not a drill's to delete. A hard link costs
/// nothing and shares one inode, so it is what every machine gets. A
/// binary on another filesystem cannot be linked to, and that machine
/// gets a copy: no scenario ever runs the binary where the developer
/// built it.
fn stand_in(bin: &Path, niwa: &Path) -> Result<PathBuf, String> {
    let stood = bin.join("niwa");
    if std::fs::hard_link(niwa, &stood).is_ok() {
        return Ok(stood);
    }
    std::fs::copy(niwa, &stood)
        .map_err(|error| format!("the binary was not put on the machine: {error}"))?;
    Ok(stood)
}
