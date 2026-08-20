//! The drill runner: a development binary that reads the scenario
//! files under `drills/scenarios/` and drives niwa through them.
//!
//! It is not a cargo test target. `replay <file>` and `--world real`
//! do not fit a test harness's arguments, and `make check` must stay
//! fast, so the scenarios run beside the shell drills instead.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};

mod execute;
mod pty;
mod report;
mod sandbox;
mod scenario;

/// The repository root, fixed at compile time so the runner finds the
/// scenarios from any working directory.
const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Runs niwa's drill scenarios.
#[derive(Parser)]
#[command(name = "drills", about)]
struct Cli {
    #[command(subcommand)]
    verb: Verb,
}

#[derive(Subcommand)]
enum Verb {
    /// Run every scenario whose id contains the filter
    Run {
        /// Part of a scenario id; without one every scenario runs
        filter: Option<String>,
        /// The machine the scenarios run against
        #[arg(long, value_enum, default_value_t = World::Stub)]
        world: World,
    },
    /// Run one scenario file by path
    Replay {
        /// Path to a scenario file
        file: PathBuf,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum World {
    Stub,
    Real,
}

fn main() -> ExitCode {
    match Cli::parse().verb {
        Verb::Run { filter, world } => {
            if world == World::Real {
                refuse_real_world();
                return ExitCode::FAILURE;
            }
            run(&discover(filter.as_deref()))
        }
        Verb::Replay { file } => run(&[file]),
    }
}

fn run(scenarios: &[PathBuf]) -> ExitCode {
    let niwa = binary();
    if !niwa.exists() {
        refuse_without_binary(&niwa);
        return ExitCode::FAILURE;
    }
    // Each scenario owns a thread, so one machine's slow command
    // never waits on another's, and a panicking assertion takes down
    // its own scenario instead of the run.
    let mut failed = 0usize;
    let verdicts = std::thread::scope(|scope| {
        // Every scenario starts before any of them is waited on.
        let mut workers = Vec::new();
        for path in scenarios {
            workers.push(scope.spawn(|| one(path, &niwa)));
        }
        workers
            .into_iter()
            .map(std::thread::ScopedJoinHandle::join)
            .collect::<Vec<_>>()
    });
    for (path, verdict) in scenarios.iter().zip(verdicts) {
        match verdict {
            Ok(Ok(id)) => println!("✓ {id}"),
            Ok(Err(report)) => {
                println!("{report}");
                failed += 1;
            }
            Err(_) => {
                println!("✗ {} · it stopped on the panic above", path.display());
                println!("  a snapshot that changed on purpose is taken with cargo insta review");
                failed += 1;
            }
        }
    }
    println!("{} · {failed} failed", count(scenarios.len(), "scenario"));
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// One scenario, from file to verdict.
fn one(path: &Path, niwa: &Path) -> Result<String, String> {
    let named = shown(path);
    let scenario = scenario::load(path).map_err(|detail| report::unreadable(&named, &detail))?;
    execute::scenario(&scenario, &named, niwa)?;
    Ok(scenario.id)
}

/// The path a report names. A discovered scenario hangs off a
/// compile-time root, and that root spelled out in full is no command
/// anybody wants to read or retype.
fn shown(path: &Path) -> PathBuf {
    path.strip_prefix(REPO).unwrap_or(path).to_path_buf()
}

/// The binary the scenarios drive. `make drills` names one; a person
/// running a scenario by hand gets this checkout's own debug build,
/// which is what the command a failure prints depends on.
fn binary() -> PathBuf {
    std::env::var_os("NIWA_BIN")
        .map_or_else(|| Path::new(REPO).join("target/debug/niwa"), PathBuf::from)
}

/// Every scenario file whose id holds the filter, in id order.
fn discover(filter: Option<&str>) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(Path::new(REPO).join("drills/scenarios")) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "luau")
        })
        .filter(|path| match (filter, path.file_stem()) {
            (Some(filter), Some(stem)) => stem.to_string_lossy().contains(filter),
            (Some(_), None) => false,
            (None, _) => true,
        })
        .collect();
    found.sort();
    found
}

/// The runner drives a binary somebody built; it never builds one.
fn refuse_without_binary(niwa: &Path) {
    eprintln!("✗ running the scenarios");
    eprintln!("  there is no binary at {}", niwa.display());
    eprintln!("  the scenarios expect a built niwa, either at that path or at NIWA_BIN");
    eprintln!("  build it with cargo build, or run make drills, which builds it first");
}

/// The four questions, in order: the real world is a later tier and
/// says so rather than running the stub world under its name.
fn refuse_real_world() {
    eprintln!("✗ running the scenarios against a real machine");
    eprintln!("  the real-world adapter is not built at this version");
    eprintln!("  run the same command without --world real");
    eprintln!("  nothing was touched");
}

/// `1 scenario`, `3 scenarios`, the way niwa's own output counts.
fn count(n: usize, singular: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {singular}s")
    }
}
