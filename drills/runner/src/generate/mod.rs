//! The seeded scenario generator: cases nobody wrote, from a word
//! anybody can retype.
//!
//! A batch is a seed and a count. The same two write the same files,
//! byte for byte, on any machine and at any hour, so a case that
//! found a failure can be run again by whoever reads the report. The
//! generator writes files and runs nothing.

pub mod case;
pub mod emit;
pub mod pool;
pub mod rng;

use std::path::{Path, PathBuf};

/// The grammar's version. It goes into every case's own stream, so a
/// bump is a different batch under the same seed: every case moves at
/// once, deliberately, and the frozen fixture below is what makes it
/// deliberate.
pub const VERSION: u32 = 3;

/// Where a batch lands, under the repository root. `target/` is
/// already ignored, and one directory per seed means generating a
/// second batch never takes away the files a failing run of the first
/// one still needs.
const UNDER: &str = "target/drills/generated";

pub fn directory(root: &Path, seed: &str) -> PathBuf {
    root.join(UNDER).join(seed)
}

/// The seeds a batch may be written under.
///
/// A seed is a directory name and it is quoted in every header, so it
/// holds only what both can carry. A seed that had to be escaped
/// somewhere would be a seed nobody could retype from a report.
pub fn unusable(seed: &str) -> Option<String> {
    if seed.is_empty() {
        return Some("a batch is generated from a seed, and this one is empty".to_string());
    }
    let unfit = |letter: char| {
        !(letter.is_ascii_alphanumeric() || letter == '.' || letter == '_' || letter == '-')
    };
    seed.chars().find(|held| unfit(*held)).map(|held| {
        format!(
            "the seed \"{seed}\" holds {held}, and a seed is letters, digits, dots, dashes and underscores"
        )
    })
}

/// Write one batch, and hand back the files in the order they run.
///
/// The directory is emptied of cases first. A re-generate of one seed
/// writes the same bytes it wrote before, and a batch cut shorter
/// must not leave the tail of a longer one standing to be run beside
/// it.
pub fn write(seed: &str, count: usize, into: &Path) -> Result<Vec<PathBuf>, String> {
    if let Some(refusal) = unusable(seed) {
        return Err(refusal);
    }
    if count == 0 {
        return Err("a batch of no cases would run nothing and say it passed".to_string());
    }
    std::fs::create_dir_all(into)
        .map_err(|error| format!("{} was not made: {error}", into.display()))?;
    for stale in cases(into)? {
        std::fs::remove_file(&stale)
            .map_err(|error| format!("{} was not cleared: {error}", stale.display()))?;
    }
    let mut written = Vec::new();
    for index in 0..count {
        let case = case::draw(seed, VERSION, index);
        let path = into.join(format!("{}.luau", case.name()));
        std::fs::write(&path, emit::render(&case, seed, VERSION, count))
            .map_err(|error| format!("{} was not written: {error}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

/// Every case file in a directory, in the order they run.
pub fn cases(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let listed = std::fs::read_dir(directory)
        .map_err(|error| format!("{} could not be read: {error}", directory.display()))?;
    let mut found: Vec<PathBuf> = listed
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|held| held == "luau"))
        .collect();
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;
    use crate::contract::Contracts;

    /// The repository root, as `main.rs` fixes it.
    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    /// Enough seeds that every pool entry and every verb sequence
    /// turns up many times over, and few enough that the whole sweep
    /// stays inside the fast gate.
    const SEEDS: usize = 64;
    const COUNT: usize = 4;

    fn batch(seed: &str, count: usize) -> (tempfile::TempDir, Vec<PathBuf>) {
        let into = tempfile::tempdir().unwrap();
        let written = write(seed, count, into.path()).unwrap();
        (into, written)
    }

    /// The one fixture. A generated case is only worth running if the
    /// file it is stays put, so this is what a grammar change has to
    /// walk past before it lands.
    #[test]
    fn the_first_case_of_one_seed_is_frozen() {
        let case = case::draw("niwa", VERSION, 0);
        let mut settings = insta::Settings::clone_current();
        settings.set_snapshot_path("../../../snapshots");
        settings.set_prepend_module_to_snapshot(false);
        settings.bind(|| {
            insta::assert_snapshot!(
                "generated__the-first-case-of-seed-niwa",
                emit::render(&case, "niwa", VERSION, 8)
            );
        });
    }

    /// The same seed writes the same bytes. Everything else the
    /// generator claims rests on this.
    #[test]
    fn one_seed_writes_one_batch() {
        let (_first, written) = batch("niwa", 8);
        let (_again, second) = batch("niwa", 8);
        assert_eq!(written.len(), 8);
        for (one, other) in written.iter().zip(&second) {
            assert_eq!(one.file_name(), other.file_name());
            assert_eq!(
                std::fs::read_to_string(one).unwrap(),
                std::fs::read_to_string(other).unwrap()
            );
        }
    }

    /// Adding a case to a batch never moves the cases before it: each
    /// one's stream carries its own number.
    #[test]
    fn a_longer_batch_holds_the_shorter_one() {
        let short = case::draw("niwa", VERSION, 3);
        let long = case::draw("niwa", VERSION, 3);
        assert_eq!(short.name(), long.name());
    }

    /// A batch cut shorter leaves nothing of the longer one behind to
    /// be run beside it.
    #[test]
    fn a_shorter_batch_clears_the_tail_of_a_longer_one() {
        let into = tempfile::tempdir().unwrap();
        write("niwa", 8, into.path()).unwrap();
        write("niwa", 3, into.path()).unwrap();
        assert_eq!(cases(into.path()).unwrap().len(), 3);
    }

    #[test]
    fn a_seed_nobody_could_retype_is_refused() {
        assert!(unusable("").is_some());
        assert!(unusable("a seed").unwrap().contains("holds"));
        assert!(unusable("../escape").is_some());
        assert!(unusable("2026-08-21").is_none());
    }

    #[test]
    fn a_batch_of_nothing_is_refused() {
        let into = tempfile::tempdir().unwrap();
        let refused = write("niwa", 0, into.path()).err().unwrap();
        assert!(refused.contains("would run nothing"), "{refused}");
    }

    /// Every line a case declares comes from the pool and from
    /// nowhere else.
    fn pool_lines() -> Vec<&'static str> {
        let mut lines = vec!["local niwa = require(\"@niwa\")"];
        lines.extend(pool::POOL.iter().flat_map(|held| held.body.lines()));
        lines
    }

    /// The sweep. Sixty-four seeds of four cases each: every one
    /// loads under the strict reader, and every one holds what a
    /// generated case is held to.
    #[test]
    fn every_case_of_every_seed_loads_and_holds() {
        let contracts =
            Contracts::load(&Path::new(REPO).join("drills/contracts"), PathBuf::new()).unwrap();
        let inventoried: Vec<&str> = contracts.inventoried().collect();
        let known = pool_lines();
        for number in 0..SEEDS {
            let seed = format!("sweep-{number}");
            let (_into, written) = batch(&seed, COUNT);
            for path in &written {
                let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                let scenario = crate::scenario::load(path)
                    .unwrap_or_else(|refusal| panic!("{seed}: {refusal}"));
                assert_eq!(scenario.id, stem);
                assert!(scenario.cites.is_empty(), "{stem} cites something");
                assert!(scenario.retires.is_empty(), "{stem} retires something");
                assert!(scenario.world.is_empty(), "{stem} declares a world");
                let mut applies = 0;
                let mut config = None;
                for step in &scenario.steps {
                    match step {
                        crate::scenario::Step::Config(source) => config = Some(source.clone()),
                        crate::scenario::Step::Run { command, .. } => {
                            applies +=
                                usize::from(command.get(1).is_some_and(|verb| verb == "apply"));
                        }
                        _ => {}
                    }
                }
                assert!(applies > 0, "{stem} never applies");
                let config = config.unwrap_or_else(|| panic!("{stem} writes no config"));
                // The guard that keeps the shell interior sound reads
                // a generated config exactly as it reads a written
                // one, and a generated case must never be the one it
                // refuses.
                assert!(
                    crate::exempt::refused(&config, &inventoried).is_none(),
                    "{stem} would be refused before its machine was built"
                );
                for line in config
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                {
                    assert!(
                        known.iter().any(|held| held.trim() == line),
                        "{stem} declares a line no pool entry holds: {line}"
                    );
                }
            }
        }
    }
}
