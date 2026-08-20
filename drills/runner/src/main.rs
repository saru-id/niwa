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
    let Some(niwa) = std::env::var_os("NIWA_BIN").map(PathBuf::from) else {
        refuse_without_binary();
        return ExitCode::FAILURE;
    };
    let mut failed = 0usize;
    for path in scenarios {
        match scenario::load(path).and_then(|scenario| {
            execute::scenario(&scenario, &niwa)
                .map(|()| scenario.id.clone())
                .map_err(|detail| format!("{} · {detail}", scenario.id))
        }) {
            Ok(id) => println!("✓ {id}"),
            Err(detail) => {
                println!("✗ {detail}");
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
fn refuse_without_binary() {
    eprintln!("✗ running the scenarios");
    eprintln!("  NIWA_BIN names no binary, so there is nothing to drive");
    eprintln!("  run the scenarios through make drills, which builds it first");
    eprintln!("  nothing ran");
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
