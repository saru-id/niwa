//! One case, written down as the scenario file a person reads and
//! `drills replay` runs.
//!
//! The header comment is the whole provenance: the seed, the
//! generator's version, the case's number, what it declares, what it
//! runs, and the command that writes it again. No new key in the file
//! format, so the strict loader reads a generated case exactly as it
//! reads a hand-written one.

use std::fmt::Write as _;
use std::path::Path;

use super::case::{Case, Verb};

/// How deep the config sits inside the emitted file: the steps list
/// is two tabs in, and the long string's contents one more.
const INDENT: &str = "\t\t\t";

/// `named` is the directory the command line spelled, when it spelled
/// one. The regenerate line has to write this file back where it
/// stands, and a batch written into a named directory is nowhere the
/// seed alone would put it.
pub fn render(case: &Case, seed: &str, version: u32, count: usize, named: Option<&Path>) -> String {
    let declared: Vec<&str> = case.declarations.iter().map(|held| held.shape).collect();
    let run: Vec<&str> = case.verbs.iter().map(|verb| verb.shape()).collect();
    let mut file = String::from("--!strict\n");
    let _ = writeln!(
        file,
        "-- generated · seed \"{seed}\" · generator {version} · case {:03}",
        case.index
    );
    let _ = writeln!(
        file,
        "-- declares {} · runs {}",
        declared.join(", "),
        run.join(", ")
    );
    let into = named.map_or_else(String::new, |named| format!(" --into {}", named.display()));
    let _ = writeln!(
        file,
        "-- regenerate: {} generate --seed {seed} --count {count}{into}",
        crate::report::DRILLS
    );
    // A generated case cites nothing. A citation is evidence somebody
    // can re-run, and a file under target/ with a rotating seed is not
    // that. One that finds a real failure is copied into
    // drills/scenarios, named, and given its cites by hand.
    let _ = writeln!(file, "return scenario {{");
    let _ = writeln!(file, "\tname = \"{}\",", case.name());
    let _ = writeln!(file, "\tcites = {{}},");
    let _ = writeln!(file, "\tbase = \"lived-in\",");
    // A case that only ever writes inside its own home holds on a
    // machine somebody else has lived on, which is what a hosted
    // runner is. One that declares a formula does not: what it would
    // find already installed there is not what it declared.
    if case.home_only() {
        let _ = writeln!(file, "\tneeds = {{ \"dirty-ok\" }},");
    }
    let _ = writeln!(file, "\n\tsteps = {{");
    let _ = writeln!(file, "\t\tgiven.config [[");
    let _ = writeln!(file, "{INDENT}local niwa = require(\"@niwa\")");
    for held in &case.declarations {
        for line in held.body.lines() {
            let _ = writeln!(file, "{INDENT}{line}");
        }
    }
    let _ = writeln!(file, "\t\t]],");
    let rooms = case.rooms();
    if !rooms.is_empty() {
        let named: Vec<String> = rooms.iter().map(|room| format!("\"{room}\"")).collect();
        let _ = writeln!(file, "\n\t\tsh [[mkdir -p {}]],", named.join(" "));
    }
    let _ = writeln!(file);
    for verb in &case.verbs {
        let _ = writeln!(file, "\t\t{},", step(*verb));
    }
    let _ = writeln!(file, "\t}},");
    let _ = writeln!(file, "}}");
    file
}

/// One verb, as the step a scenario file spells.
fn step(verb: Verb) -> String {
    match verb {
        Verb::Update => "run \"niwa update\"".to_string(),
        Verb::Apply => "run \"niwa apply --yes\"".to_string(),
        Verb::Killed(call) => format!("run \"niwa apply --yes\" {{ kill = at.step({call}) }}"),
        Verb::Undo => "run \"niwa undo --yes\"".to_string(),
        Verb::Plan(0) => "run \"niwa plan\"".to_string(),
        Verb::Plan(exit) => format!("run \"niwa plan\" {{ exit = {exit} }}"),
        Verb::Check => "run \"niwa check\"".to_string(),
        Verb::Drift(command) => format!("sh [[{command}]]"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;
    use crate::generate::case::draw;

    /// The header carries everything a reader needs to make this file
    /// again, and the name is the one the file's own stem will be.
    #[test]
    fn the_header_names_the_seed_the_version_and_the_case() {
        let case = draw("niwa", 1, 7);
        let file = render(&case, "niwa", 1, 8, None);
        assert!(
            file.contains("-- generated · seed \"niwa\" · generator 1 · case 007"),
            "{file}"
        );
        assert!(
            file.contains("-- regenerate: cargo run -q -p drills-runner --bin drills -- generate --seed niwa --count 8"),
            "{file}"
        );
        assert!(
            file.contains(&format!("name = \"{}\",", case.name())),
            "{file}"
        );
        assert!(file.contains("cites = {},"), "{file}");
    }

    /// A batch written somewhere the seed alone would not put it
    /// carries that directory in the line that writes it again.
    #[test]
    fn the_regenerate_line_carries_a_named_directory() {
        let case = draw("niwa", 1, 7);
        let file = render(&case, "niwa", 1, 8, Some(Path::new("/tmp/batch")));
        assert!(
            file.contains("-- regenerate: cargo run -q -p drills-runner --bin drills -- generate --seed niwa --count 8 --into /tmp/batch"),
            "{file}"
        );
    }

    /// A case that stays inside its own home says so, and one that
    /// declares a formula says nothing: the runner's Homebrew prefix
    /// is the job's, and what a case would find installed there is not
    /// what it declared.
    #[test]
    fn a_case_that_stays_in_its_own_home_says_it_holds_on_a_lived_in_machine() {
        let homely = Case {
            index: 0,
            declarations: vec![&crate::generate::pool::POOL[0]],
            verbs: vec![crate::generate::case::Verb::Apply],
        };
        assert!(render(&homely, "niwa", 1, 1, None).contains("needs = { \"dirty-ok\" },"));
        let brewed = Case {
            index: 0,
            declarations: vec![
                &crate::generate::pool::POOL[0],
                crate::generate::pool::POOL
                    .iter()
                    .find(|held| !held.home_only)
                    .unwrap(),
            ],
            verbs: vec![crate::generate::case::Verb::Apply],
        };
        assert!(!render(&brewed, "niwa", 1, 1, None).contains("needs ="));
    }

    /// A machine with no rooms to make gets no hand step at all.
    #[test]
    fn a_case_that_needs_no_room_runs_no_hand_command() {
        let case = Case {
            index: 0,
            declarations: vec![&crate::generate::pool::POOL[0]],
            verbs: vec![crate::generate::case::Verb::Apply],
        };
        assert!(!render(&case, "niwa", 1, 1, None).contains("sh [["));
    }
}
