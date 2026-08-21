//! The Luau embedding: a sandboxed VM with hard limits and an alias
//! resolver, and nothing else.
//!
//! The sandbox is load bearing. A config cannot open files, spawn
//! processes, or load libraries; every effect goes through the API
//! table that `require("@niwa")` returns. That is what makes the plan
//! complete, the journal trustworthy, and third-party modules
//! inspectable before they run.

mod resolver;

use std::path::Path;
use std::time::{Duration, Instant};

use mlua::{Lua, VmState};

use crate::error::Error;
use crate::paths::Paths;

pub use resolver::{load_external, load_host};

pub struct Limits {
    /// Wall-clock budget for one whole config run.
    pub time: Duration,
    /// Ceiling for the VM's allocations.
    pub memory: usize,
}

impl Default for Limits {
    /// The one place that reads `NIWA_SCRIPT_CAP`. What the value does
    /// is all in `within`, where a test hands one in without touching
    /// the environment every other test runs under.
    fn default() -> Self {
        Self::within(std::env::var_os("NIWA_SCRIPT_CAP").as_deref())
    }
}

/// A cap only ever shortens. A value that names no duration is a
/// value nobody can act on, and leaves the clock as it was.
fn cap(time: Duration, spelled: Option<&std::ffi::OsStr>) -> Duration {
    spelled
        .and_then(std::ffi::OsStr::to_str)
        .and_then(crate::util::parse_duration)
        .map_or(time, |held| time.min(held))
}

impl Limits {
    /// The limits one config run is built with, under the cap it was
    /// given. Ten seconds is generous for a config and hostile to a
    /// hang: an accidental `while true` dies in seconds pointing at
    /// the config line, and a runaway table cannot exhaust the
    /// machine.
    ///
    /// Ten seconds is also longer than a test can wait out and shorter
    /// than the effects an execute pass drives, so a drill proving the
    /// two clocks are separate shortens this one. The variable belongs
    /// to the testing tiers; `docs/testing.md` names it.
    ///
    /// `execute` is out of the cap's reach on purpose: the execute
    /// pass's own clock is what lets a slow installer land inside a
    /// script that still has lines to run.
    fn within(spelled: Option<&std::ffi::OsStr>) -> Self {
        Self {
            time: cap(Duration::from_secs(10), spelled),
            memory: 256 * 1024 * 1024,
        }
    }

    /// The execute pass runs real effects inside the script's clock:
    /// installers and downloads take minutes and carry their own
    /// deadlines. Two hours bounds a worst-case first provisioning
    /// without ever bounding it wrongly; the plan pass already ran
    /// the same script's pure code under the ten-second default.
    pub const fn execute() -> Self {
        Self {
            time: Duration::from_hours(2),
            memory: 256 * 1024 * 1024,
        }
    }
}

pub struct Runtime {
    lua: Lua,
    time: Duration,
}

impl Runtime {
    /// Build the VM: resolver, sandbox, limits, and whatever API the
    /// caller installs. The runtime never names the binding layer —
    /// the caller hands it in, which is what keeps this module at the
    /// bottom of the crate.
    pub fn new(
        paths: &Paths,
        limits: &Limits,
        install: impl FnOnce(&Lua) -> mlua::Result<mlua::Table>,
    ) -> Result<Self, Error> {
        let root: &Path = &paths.config;
        let lua = Lua::new();
        lua.set_memory_limit(limits.memory).map_err(Error::from)?;

        resolver::install(&lua, root).map_err(Error::from)?;

        // Luau ships `loadstring`. A config that builds code out of
        // strings cannot be read before it runs, and inspectability is
        // the point of the sandbox, so it goes.
        lua.globals()
            .set("loadstring", mlua::Value::Nil)
            .map_err(Error::from)?;

        let api = install(&lua).map_err(Error::from)?;
        lua.set_named_registry_value(resolver::NIWA_API, api)
            .map_err(Error::from)?;

        lua.sandbox(true).map_err(Error::from)?;

        Ok(Self {
            lua,
            time: limits.time,
        })
    }

    /// The config-relative names of every chunk that loaded.
    pub fn loaded(&self) -> Vec<String> {
        resolver::loaded(&self.lua)
    }

    /// Run `init.luau` from the config root, on the clock.
    pub fn run_entry(&self) -> Result<(), Error> {
        let deadline = Instant::now() + self.time;
        self.lua.set_interrupt(move |_| {
            if Instant::now() < deadline {
                Ok(VmState::Continue)
            } else {
                Err(mlua::Error::RuntimeError(
                    "the config ran past its time limit".to_string(),
                ))
            }
        });
        let result = resolver::run_entry(&self.lua);
        self.lua.remove_interrupt();
        result.map_err(Error::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox_with(config: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("init.luau"), config).unwrap();
        dir
    }

    fn paths_in(dir: &Path) -> Paths {
        Paths {
            home: dir.to_path_buf(),
            config: dir.to_path_buf(),
            state: dir.join("state"),
            brew_prefix: dir.join("brew"),
            data: dir.join(".local/share"),
        }
    }

    #[test]
    fn a_config_that_never_finishes_dies_at_the_time_limit() {
        let dir = sandbox_with("while true do end");
        let limits = Limits {
            time: Duration::from_millis(200),
            memory: 64 * 1024 * 1024,
        };
        let runtime = Runtime::new(&paths_in(dir.path()), &limits, Lua::create_table).unwrap();
        let started = Instant::now();
        let error = runtime.run_entry().unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(error.to_string().contains("config failed to load"));
        let Error::Script { detail } = error else {
            panic!("expected a script error");
        };
        assert!(detail.contains("time limit"), "{detail}");
    }

    /// The cap shortens the script clock and never lengthens it, and
    /// the execute pass keeps the two hours it needs for an installer
    /// whatever the variable says.
    #[test]
    fn the_script_cap_only_ever_shortens() {
        use std::ffi::OsStr;
        let ten = Duration::from_secs(10);
        assert_eq!(
            cap(ten, Some(OsStr::new("800ms"))),
            Duration::from_millis(800)
        );
        assert_eq!(cap(ten, Some(OsStr::new("30s"))), ten);
        assert_eq!(cap(ten, Some(OsStr::new("soon"))), ten);
        assert_eq!(cap(ten, None), ten);
        assert_eq!(Limits::execute().time, Duration::from_hours(2));
    }

    /// The cap reaches the clock a run is built with. The test hands
    /// the value in rather than exporting it. `set_var` is unsafe, and
    /// one test's environment is every parallel test's.
    #[test]
    fn the_script_cap_shortens_the_clock_a_run_is_built_with() {
        use std::ffi::OsStr;
        assert_eq!(
            Limits::within(Some(OsStr::new("800ms"))).time,
            Duration::from_millis(800)
        );
        assert_eq!(Limits::within(None).time, Duration::from_secs(10));
    }

    #[test]
    fn a_runaway_allocation_hits_the_memory_ceiling() {
        let dir =
            sandbox_with("local t = {}\nwhile true do t[#t + 1] = string.rep(\"x\", 65536) end");
        let limits = Limits {
            time: Duration::from_secs(30),
            memory: 8 * 1024 * 1024,
        };
        let runtime = Runtime::new(&paths_in(dir.path()), &limits, Lua::create_table).unwrap();
        let error = runtime.run_entry().unwrap_err();
        let Error::Script { detail } = error else {
            panic!("expected a script error");
        };
        assert!(detail.contains("memory"), "{detail}");
    }
}
