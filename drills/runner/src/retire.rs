//! `drills retire`: what the scenarios have taken over from a shell
//! drill, and what is still that drill's alone.
//!
//! A shell drill is deleted when every numbered check it makes is
//! either claimed by a scenario or excused by one. Both are written in
//! the scenario's own header, so the claim and the thing that proves
//! it live in one file, and this verb is what holds them to each
//! other.
//!
//! It reports one check at a time and never a range. A range in a
//! claim would cover checks nobody read.

use std::path::{Path, PathBuf};

use crate::scenario::{self, Residue};

/// One shell drill, and every numbered check it makes.
pub struct Drill {
    /// The two digits its file leads with.
    pub number: String,
    pub checks: Vec<String>,
}

/// One check a scenario says it took over.
pub struct Claim {
    pub scenario: String,
    pub check: String,
}

/// One check a scenario says the drill keeps.
pub struct Excuse {
    pub scenario: String,
    pub residue: Residue,
}

/// What every scenario claims and excuses, in scenario order.
pub fn claimed(scenarios: &[PathBuf]) -> Result<(Vec<Claim>, Vec<Excuse>), String> {
    let mut claims = Vec::new();
    let mut excuses = Vec::new();
    for path in scenarios {
        let scenario = scenario::load(path)?;
        for check in scenario.retires {
            claims.push(Claim {
                scenario: scenario.id.clone(),
                check,
            });
        }
        for residue in scenario.residue {
            excuses.push(Excuse {
                scenario: scenario.id.clone(),
                residue,
            });
        }
    }
    Ok((claims, excuses))
}

/// Every shell drill still in the tree, in number order.
pub fn drills(directory: &Path) -> Result<Vec<Drill>, String> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(directory)
        .map_err(|error| format!("{} could not be read: {error}", directory.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|held| held == "sh"))
        .filter(|path| number(path).is_some())
        .collect();
    found.sort();
    let mut drills = Vec::new();
    for path in &found {
        let number = number(path).ok_or_else(|| format!("{} is no shell drill", path.display()))?;
        let source = std::fs::read_to_string(path)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
        drills.push(Drill {
            number,
            checks: checks(&source),
        });
    }
    Ok(drills)
}

/// The two digits a drill's file name leads with.
fn number(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let (digits, rest) = name.split_at_checked(2)?;
    (digits.chars().all(|held| held.is_ascii_digit()) && rest.starts_with('-'))
        .then(|| digits.to_string())
}

/// Every numbered check the drill script makes.
///
/// A check opens its own line, which is what tells the assertion from
/// the word `check` anywhere else in the script.
fn checks(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("check "))
        .filter_map(|rest| rest.split_ascii_whitespace().next())
        .filter(|held| scenario::names_a_check(&format!("00.{held}")))
        .map(ToString::to_string)
        .collect()
}

/// Every claim and excuse that names a check its drill does not make.
///
/// A drill whose file is gone is not judged: its checks were claimed
/// before it went, and nothing is left to hold the claim against.
pub fn misnamed(drills: &[Drill], claims: &[Claim], excuses: &[Excuse]) -> Vec<String> {
    let mut wrong = Vec::new();
    let named = |whose: &str, check: &str| -> Option<String> {
        let (number, held) = check.split_once('.')?;
        let drill = drills.iter().find(|drill| drill.number == number)?;
        (!drill.checks.iter().any(|has| has == held))
            .then(|| format!("{whose} names {check}, and drill {number} makes no such check"))
    };
    for claim in claims {
        wrong.extend(named(&claim.scenario, &claim.check));
    }
    for excuse in excuses {
        wrong.extend(named(&excuse.scenario, &excuse.residue.check));
    }
    wrong
}

/// The report, and whether the gate is green.
///
/// A drill nothing claims is untouched: it is running, it is proving
/// what it proves, and nobody has started taking it over. A drill some
/// scenario claims part of must be accounted for whole, because a
/// check left out of both lists is a claim about niwa that is about to
/// stop being made.
pub fn survey(
    drills: &[Drill],
    claims: &[Claim],
    excuses: &[Excuse],
    only: Option<&str>,
) -> (String, bool) {
    use std::fmt::Write as _;
    let mut report = String::new();
    let mut green = true;
    for wrong in misnamed(drills, claims, excuses) {
        let _ = writeln!(report, "✗ {wrong}");
        green = false;
    }
    for drill in drills {
        if only.is_some_and(|asked| asked != drill.number) {
            continue;
        }
        let held = |check: &str| format!("{}.{check}", drill.number);
        let taken: Vec<&Claim> = claims
            .iter()
            .filter(|claim| drill.checks.iter().any(|check| held(check) == claim.check))
            .collect();
        let left: Vec<&Excuse> = excuses
            .iter()
            .filter(|excuse| {
                drill
                    .checks
                    .iter()
                    .any(|check| held(check) == excuse.residue.check)
            })
            .collect();
        if taken.is_empty() && left.is_empty() {
            let _ = writeln!(
                report,
                "· {} · untouched · {} checks",
                drill.number,
                drill.checks.len()
            );
            continue;
        }
        let unclaimed: Vec<String> = drill
            .checks
            .iter()
            .map(|check| held(check))
            .filter(|check| {
                !taken.iter().any(|claim| &claim.check == check)
                    && !left.iter().any(|excuse| &excuse.residue.check == check)
            })
            .collect();
        let _ = writeln!(
            report,
            "{} {} · {} claimed · {} residual · {} unclaimed",
            if unclaimed.is_empty() { "✓" } else { "✗" },
            drill.number,
            taken.len(),
            left.len(),
            unclaimed.len()
        );
        for claim in &taken {
            let _ = writeln!(report, "    {} · {}", claim.check, claim.scenario);
        }
        for excuse in &left {
            let _ = writeln!(
                report,
                "    {} · residue · {} · {}",
                excuse.residue.check,
                excuse.residue.rows.join(", "),
                excuse.residue.why
            );
        }
        for check in &unclaimed {
            let _ = writeln!(
                report,
                "    {check} · nothing claims it and nothing excuses it"
            );
            green = false;
        }
    }
    if only.is_some_and(|asked| !drills.iter().any(|drill| drill.number == asked)) {
        let _ = writeln!(
            report,
            "· {} · no such drill is in the tree any more",
            only.unwrap_or_default()
        );
    }
    (report, green)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// The repository root, as `main.rs` fixes it.
    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    /// Freeze: every check a scenario claims or excuses is a check its
    /// drill makes. A claim on a check that never existed would read
    /// as coverage and prove nothing, and the survey that deletes the
    /// drill would count it.
    ///
    /// A drill already deleted is not judged. Its checks were held
    /// against it while it stood, which is the only time they could be.
    #[test]
    fn every_retired_check_exists() {
        let root = std::path::Path::new(REPO);
        let mut scenarios: Vec<PathBuf> = std::fs::read_dir(root.join("drills/scenarios"))
            .ok()
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|held| held == "luau"))
            .collect();
        scenarios.sort();
        let (claims, excuses) = claimed(&scenarios).ok().unwrap();
        let drills = drills(&root.join("drills")).ok().unwrap();
        assert!(!drills.is_empty());
        assert_eq!(misnamed(&drills, &claims, &excuses), Vec::<String>::new());
    }

    fn drill(number: &str, checks: &[&str]) -> Drill {
        Drill {
            number: number.to_string(),
            checks: checks.iter().map(ToString::to_string).collect(),
        }
    }

    fn claim(check: &str) -> Claim {
        Claim {
            scenario: "a-scenario".to_string(),
            check: check.to_string(),
        }
    }

    fn excuse(check: &str) -> Excuse {
        Excuse {
            scenario: "a-scenario".to_string(),
            residue: Residue {
                check: check.to_string(),
                rows: vec!["C07-06".to_string()],
                why: "the wall clock is real-world only".to_string(),
            },
        }
    }

    /// A check opens its own line. The word anywhere else in a drill
    /// script is that script's business.
    #[test]
    fn the_checks_are_the_lines_that_open_with_one() {
        let source = "niwa check\n\
             check 1 \"a fresh sandbox has pending work\" test 1 -eq 1\n\
             \tcheck 2b \"piped progress is plain\" sh -c \"grep check x\"\n\
             echo \"check nothing\"\n";
        assert_eq!(checks(source), ["1", "2b"]);
    }

    #[test]
    fn a_drill_nothing_claims_is_untouched_and_green() {
        let (report, green) = survey(&[drill("02", &["1", "2"])], &[], &[], None);
        assert_eq!(report, "· 02 · untouched · 2 checks\n");
        assert!(green);
    }

    #[test]
    fn a_drill_claimed_whole_is_green() {
        let (report, green) = survey(
            &[drill("01", &["1", "2"])],
            &[claim("01.1"), claim("01.2")],
            &[],
            None,
        );
        assert!(report.starts_with("✓ 01 · 2 claimed · 0 residual · 0 unclaimed"));
        assert!(green);
    }

    /// The whole point: a check nobody took and nobody excused would
    /// stop being proved the day the drill goes.
    #[test]
    fn a_check_nothing_claims_or_excuses_is_red() {
        let (report, green) = survey(&[drill("01", &["1", "2"])], &[claim("01.1")], &[], None);
        assert!(
            report.contains("✗ 01 · 1 claimed · 0 residual · 1 unclaimed"),
            "{report}"
        );
        assert!(
            report.contains("01.2 · nothing claims it and nothing excuses it"),
            "{report}"
        );
        assert!(!green);
    }

    /// A partial retirement is green when what stays behind says so,
    /// with the rows that go on citing it.
    #[test]
    fn a_check_a_scenario_excuses_is_green_and_named() {
        let (report, green) = survey(
            &[drill("14", &["1", "2"])],
            &[claim("14.1")],
            &[excuse("14.2")],
            None,
        );
        assert!(
            report.contains("✓ 14 · 1 claimed · 1 residual · 0 unclaimed"),
            "{report}"
        );
        assert!(report.contains("14.2 · residue · C07-06 ·"), "{report}");
        assert!(green);
    }

    #[test]
    fn a_claim_on_a_check_the_drill_does_not_make_is_red() {
        let (report, green) = survey(&[drill("01", &["1"])], &[claim("01.9")], &[], None);
        assert!(
            report.contains("a-scenario names 01.9, and drill 01 makes no such check"),
            "{report}"
        );
        assert!(!green);
    }

    /// The claim outlives the drill by design: it is deleted only
    /// after the claim was held against it and held.
    #[test]
    fn a_claim_on_a_drill_that_is_gone_is_nothing_to_hold() {
        assert!(misnamed(&[], &[claim("01.9")], &[]).is_empty());
    }

    #[test]
    fn one_drill_is_surveyed_on_its_own() {
        let (report, green) = survey(
            &[drill("01", &["1"]), drill("02", &["1"])],
            &[claim("01.1")],
            &[],
            Some("01"),
        );
        assert_eq!(
            report,
            "✓ 01 · 1 claimed · 0 residual · 0 unclaimed\n    01.1 · a-scenario\n"
        );
        assert!(green);
    }

    #[test]
    fn a_drill_that_is_gone_says_so_rather_than_reporting_nothing() {
        let (report, green) = survey(&[drill("02", &["1"])], &[], &[], Some("13"));
        assert_eq!(report, "· 13 · no such drill is in the tree any more\n");
        assert!(green);
    }
}
