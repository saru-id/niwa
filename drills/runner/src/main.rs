//! The drill runner: a development binary that reads the scenario
//! files under `drills/scenarios/` and drives niwa through them.
//!
//! It is not a cargo test target. `replay <file>` and `--world real`
//! do not fit a test harness's arguments, and `make check` must stay
//! fast, so the scenarios run beside the shell drills instead.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand, ValueEnum};

use contract::Contracts;

mod contract;
mod execute;
mod inventory;
mod luau;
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
            match discover(&Path::new(REPO).join("drills/scenarios"), filter.as_deref()) {
                Ok(scenarios) => run(&scenarios),
                Err(refusal) => {
                    eprintln!("{refusal}");
                    ExitCode::FAILURE
                }
            }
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
    // The shim is built by the same `cargo build` as the binary under
    // test, so it sits beside it wherever that was put.
    let shim = niwa.with_file_name("niwa-drill-shim");
    if !shim.exists() {
        refuse_without_shim(&shim);
        return ExitCode::FAILURE;
    }
    let contracts = match Contracts::load(&Path::new(REPO).join("drills/contracts"), shim) {
        Ok(contracts) => contracts,
        Err(detail) => {
            eprintln!("{}", report::uncompiled(&detail));
            return ExitCode::FAILURE;
        }
    };
    // Each scenario owns a thread, so one machine's slow command
    // never waits on another's, and a panicking assertion takes down
    // its own scenario instead of the run.
    let mut failed = 0usize;
    let started = Instant::now();
    let verdicts = std::thread::scope(|scope| {
        // Every scenario starts before any of them is waited on.
        let mut workers = Vec::new();
        for path in scenarios {
            workers.push(scope.spawn(|| {
                let started = Instant::now();
                (one(path, &niwa, &contracts), started.elapsed())
            }));
        }
        workers
            .into_iter()
            .map(std::thread::ScopedJoinHandle::join)
            .collect::<Vec<_>>()
    });
    let wall = started.elapsed();
    for (path, verdict) in scenarios.iter().zip(verdicts) {
        match verdict {
            Ok((Ok(id), elapsed)) => println!("✓ {id} · {}", spelled(elapsed)),
            Ok((Err(report), _)) => {
                println!("{report}");
                failed += 1;
            }
            Err(_) => {
                println!(
                    "✗ {} · it stopped on the panic above",
                    shown(path).display()
                );
                println!("  the scenario made no report of its own");
                println!("  read the panic, then run that one scenario again");
                println!("  the machine it ran on went away with the thread");
                failed += 1;
            }
        }
    }
    let plural = if scenarios.len() == 1 { "" } else { "s" };
    println!(
        "{} scenario{plural} · {failed} failed · {}",
        scenarios.len(),
        spelled(wall)
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// One scenario, from file to verdict.
fn one(path: &Path, niwa: &Path, contracts: &Contracts) -> Result<String, String> {
    let named = shown(path);
    let scenario = scenario::load(path).map_err(|detail| report::unreadable(&named, &detail))?;
    execute::scenario(&scenario, &named, niwa, contracts)?;
    Ok(scenario.id)
}

/// What a scenario cost, to a tenth of a second. This tier is
/// budgeted in tens of seconds, so anything finer is noise.
fn spelled(elapsed: Duration) -> String {
    format!("{:.1}s", elapsed.as_secs_f64())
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
///
/// A directory the runner cannot read and a filter that matches no id
/// are both refusals. Either one would otherwise report a green run
/// of nothing at all, which is the one verdict a gate must never give
/// by accident.
fn discover(directory: &Path, filter: Option<&str>) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(directory).map_err(|error| {
        format!(
            "✗ finding the scenarios\n  \
             {} could not be read: {error}\n  \
             run the drills from a checkout that still holds that directory\n  \
             nothing was touched",
            shown(directory).display()
        )
    })?;
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "luau")
        })
        .filter(|path| {
            filter.is_none_or(|filter| {
                path.file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().contains(filter))
            })
        })
        .collect();
    found.sort();
    if let Some(filter) = filter
        && found.is_empty()
    {
        return Err(format!(
            "✗ finding the scenarios whose id holds \"{filter}\"\n  \
             no scenario id holds it\n  \
             run the same command without the filter to see every scenario\n  \
             nothing was touched"
        ));
    }
    Ok(found)
}

/// The runner drives a binary somebody built; it never builds one.
///
/// The check is here rather than left to the terminal, which reports
/// a missing binary as an aborted fork inside the transcript.
fn refuse_without_binary(niwa: &Path) {
    eprintln!("✗ running the scenarios");
    eprintln!("  there is no binary at {}", niwa.display());
    eprintln!("  the scenarios drive a built niwa, at that path or at NIWA_BIN");
    eprintln!("  build it with cargo build, or run make drills, which builds it first");
    eprintln!("  nothing was touched");
}

/// Every tool a scenario's machine offers is a symlink to the shim,
/// so without it the machine has no tools at all.
fn refuse_without_shim(shim: &Path) {
    eprintln!("✗ running the scenarios");
    eprintln!("  there is no shim at {}", shim.display());
    eprintln!("  every tool on a scenario's machine is a symlink to that binary");
    eprintln!("  build it with cargo build, or run make drills, which builds it first");
    eprintln!("  nothing was touched");
}

/// The four questions, in order: the real world is a later tier and
/// says so rather than running the stub world under its name.
fn refuse_real_world() {
    eprintln!("✗ running the scenarios against a real machine");
    eprintln!("  the real-world adapter is not built at this version");
    eprintln!("  run the same command without --world real");
    eprintln!("  nothing was touched");
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn scenarios() -> PathBuf {
        Path::new(REPO).join("drills/scenarios")
    }

    #[test]
    fn a_directory_that_cannot_be_read_is_a_refusal() {
        let elsewhere = tempfile::tempdir().unwrap();
        let refused = discover(&elsewhere.path().join("gone"), None)
            .err()
            .unwrap();
        assert!(refused.contains("could not be read"), "{refused}");
        assert!(refused.contains("nothing was touched"), "{refused}");
    }

    #[test]
    fn a_filter_that_selects_nothing_is_a_refusal() {
        let refused = discover(&scenarios(), Some("no-scenario-holds-this"))
            .err()
            .unwrap();
        assert!(refused.contains("no scenario id holds it"), "{refused}");
    }

    #[test]
    fn without_a_filter_every_scenario_is_found() {
        assert!(!discover(&scenarios(), None).unwrap().is_empty());
    }
}
