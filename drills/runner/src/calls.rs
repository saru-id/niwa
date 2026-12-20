//! `expect.calls`: what a scenario asks of the ordered call ledger.
//!
//! A shim appends one line for each call it answers, before it acts,
//! so the ledger is the record of what niwa asked the machine for, in
//! the order it asked. A call the machine refuses or freezes appends
//! nothing, so the ledger holds the calls that got an answer. A query
//! is a step like any other, and it reads the ledger as it stands when
//! its turn comes: a query placed after step six sees step six's calls
//! and nothing later.

use crate::inventory::{Call, Entry, Tool, Word};
use crate::machine::Machine;
use crate::report::Trouble;

/// One question about the ledger.
pub enum Check {
    /// This many calls match the pattern.
    Count(usize),
    /// The first call matching the pattern comes before the first
    /// call matching this one.
    Before(String),
    /// No call matching the pattern came after this step.
    UnchangedSince(u32),
    /// No call at all came after this step.
    NoneSince(u32),
}

impl Check {
    /// The query as the scenario file writes it, for a report.
    pub fn spoken(&self, pattern: Option<&str>) -> String {
        let named = pattern.map_or_else(String::new, |pattern| format!("\"{pattern}\""));
        let call = match self {
            Self::Count(times) => format!("count({times})"),
            Self::Before(other) => format!("before(\"{other}\")"),
            Self::UnchangedSince(step) => format!("unchanged_since(step({step}))"),
            Self::NoneSince(step) => format!("none_since(step({step}))"),
        };
        format!("expect.calls({named}):{call}")
    }
}

/// Answer one query against the machine's ledger.
pub fn assert(machine: &Machine, pattern: Option<&str>, check: &Check) -> Result<(), Trouble> {
    let ledger = read(&machine.ledger().map_err(|happened| {
        Trouble::plain(
            happened,
            "the machine answers for the calls niwa made on it".to_string(),
        )
    })?)?;
    match check {
        Check::Count(times) => count(&ledger, pattern, *times),
        Check::Before(other) => before(&ledger, pattern, other),
        Check::UnchangedSince(step) => unchanged(&ledger, pattern, *step),
        Check::NoneSince(step) => none(&ledger, *step),
    }
}

/// Every pattern begins a call the machines can make.
///
/// A pattern whose first word is no tool matches nothing, and neither
/// does one that begins no invocation any of that tool's entries hold:
/// a query that can never match asserts nothing, and `count(0)` on it
/// is green whatever the run did. Both are refused before the machine
/// is built, because nothing about the run would show them.
pub fn unknown(pattern: Option<&str>, check: &Check, tools: &[Tool]) -> Option<String> {
    let mut named = pattern.into_iter().chain(match check {
        Check::Before(other) => Some(other.as_str()),
        Check::Count(_) | Check::UnchangedSince(_) | Check::NoneSince(_) => None,
    });
    named.find_map(|pattern| unmatchable(pattern, tools))
}

/// Why the machines can answer this pattern with nothing, if they can.
fn unmatchable(pattern: &str, tools: &[Tool]) -> Option<String> {
    let words: Vec<&str> = pattern.split_ascii_whitespace().collect();
    let first = words.first()?;
    let Some(tool) = tools.iter().find(|tool| &tool.name == first) else {
        return Some(format!(
            "\"{pattern}\" starts with no tool this machine holds"
        ));
    };
    if tool.entries.iter().any(|entry| begins(&words[1..], entry)) {
        return None;
    }
    Some(format!(
        "\"{pattern}\" begins no call the {first} contract makes"
    ))
}

/// Could an invocation this entry holds begin with these words?
///
/// Fewer words than the shape is a prefix of it; a placeholder stands
/// for any word its kind fits, and a trailing `Rest` for one or more.
/// This is the prefix half of `Entry::binds`: a query names the calls
/// it counts by their leading words, and a pattern that begins no call
/// any entry holds counts nothing.
fn begins(words: &[&str], entry: &Entry) -> bool {
    let mut shape = entry.argv.iter();
    let mut current = shape.next();
    for &word in words {
        match current {
            None => return false,
            Some(Word::Literal(text)) => {
                if word != text.as_str() {
                    return false;
                }
                current = shape.next();
            }
            Some(Word::One { kind, .. }) => {
                if !kind.fits(word) {
                    return false;
                }
                current = shape.next();
            }
            // A `Rest` holds one word or more, so it stands where the
            // next word goes as well.
            Some(Word::Rest { kind, .. }) => {
                if !kind.fits(word) {
                    return false;
                }
            }
        }
    }
    true
}

/// What niwa asked the machine for, out of the ledger the machine
/// answered with.
///
/// A line that will not read back is a red gate: an answer drawn from
/// a ledger the runner only partly understood would be worse than no
/// answer. A line the scenario's own hand wrote is dropped: an `sh`
/// step is the scenario moving the machine, not niwa, and counting it
/// would make one ledger answer for two hands.
pub fn read(held: &str) -> Result<Vec<Call>, Trouble> {
    let mut ledger = Vec::new();
    for line in held.lines() {
        let call = serde_json::from_str::<Call>(line).map_err(|error| {
            Trouble::plain(
                format!("the ledger holds a line that is not a call: {error}"),
                "every shim writes one whole line per call".to_string(),
            )
        })?;
        if !call.hand {
            ledger.push(call);
        }
    }
    Ok(ledger)
}

fn count(ledger: &[Call], pattern: Option<&str>, wanted: usize) -> Result<(), Trouble> {
    let matched = tally(ledger, pattern, None)?;
    if matched.len() == wanted {
        return Ok(());
    }
    let named = if matched.is_empty() || matched.len() > LISTED {
        String::new()
    } else {
        let spelled: Vec<String> = matched
            .iter()
            .map(|place| format!("`{}`", asked(&ledger[*place])))
            .collect();
        format!(": {}", spelled.join(", "))
    };
    Err(Trouble::judged(
        format!("the ledger holds {} of them{named}", matched.len()),
        format!("the scenario expects {wanted}"),
    ))
}

fn before(ledger: &[Call], pattern: Option<&str>, other: &str) -> Result<(), Trouble> {
    let first = tally(ledger, pattern, None)?;
    let second = tally(ledger, Some(other), None)?;
    let (Some(first), Some(second)) = (first.first(), second.first()) else {
        return Err(Trouble::judged(
            "one of them was never asked for".to_string(),
            "an order holds between two calls the ledger has both of".to_string(),
        ));
    };
    if first < second {
        return Ok(());
    }
    Err(Trouble::judged(
        format!("`{}` came first", asked(&ledger[*second])),
        format!(
            "the scenario expects `{}` before it",
            asked(&ledger[*first])
        ),
    ))
}

fn unchanged(ledger: &[Call], pattern: Option<&str>, step: u32) -> Result<(), Trouble> {
    let matched = tally(ledger, pattern, Some(step))?;
    let Some(place) = matched.into_iter().next() else {
        return Ok(());
    };
    Err(Trouble::judged(
        format!("`{}` was asked for again", asked(&ledger[place])),
        format!("the scenario expects nothing matching it after step {step}"),
    ))
}

fn none(ledger: &[Call], step: u32) -> Result<(), Trouble> {
    let Some(call) = ledger.iter().find(|call| call.step > step) else {
        return Ok(());
    };
    Err(Trouble::judged(
        format!("`{}` was asked for at step {}", asked(call), call.step),
        format!("the scenario expects no call at all after step {step}"),
    ))
}

/// Which lines the pattern holds, by their place in the ledger.
///
/// `after` narrows the ledger to the calls the query is about. A line
/// from before that step answers nothing, and a truncated one from
/// before it must not refuse the query either.
///
/// A line the cap cut is answered by neither yes nor no: the words it
/// lost may be the words the pattern wanted. It is named instead.
fn tally(
    ledger: &[Call],
    pattern: Option<&str>,
    after: Option<u32>,
) -> Result<Vec<usize>, Trouble> {
    // A query with no pattern is about every call, and an empty word
    // list begins every invocation.
    let words: Vec<&str> = pattern
        .unwrap_or_default()
        .split_ascii_whitespace()
        .collect();
    let mut matched = Vec::new();
    for (place, call) in ledger.iter().enumerate() {
        if after.is_some_and(|step| call.step <= step) {
            continue;
        }
        let elements = elements(call);
        if elements.starts_with(&words) {
            matched.push(place);
        } else if call.truncated && words.starts_with(&elements) {
            return Err(Trouble::plain(
                format!(
                    "the ledger's line for `{}` lost words to the line cap",
                    asked(call)
                ),
                format!(
                    "a query for \"{}\" reads argv the ledger kept whole",
                    words.join(" ")
                ),
            ));
        }
    }
    Ok(matched)
}

/// The tool and its arguments, one element each.
///
/// A pattern is matched against these and never against the printed
/// line, so no pattern can match across the boundary between two of
/// them: `osascript -e {script}` carries a whole script, spaces and
/// all, in one element. A pattern is split on its own spaces, so it
/// cannot name an element that holds one; it names the elements
/// before it and covers the rest of the invocation.
fn elements(call: &Call) -> Vec<&str> {
    std::iter::once(call.tool.as_str())
        .chain(call.argv.iter().map(String::as_str))
        .collect()
}

/// The invocation as a person would retype it, the same string the
/// shim's own refusal prints.
fn asked(call: &Call) -> String {
    elements(call).join(" ")
}

/// How many matched calls a report spells out. A whole invocation is
/// long, so four is as many as fit one readable line; past that the
/// report gives the count alone.
const LISTED: usize = 4;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn call(tool: &str, argv: &[&str], step: u32) -> Call {
        Call {
            tool: tool.to_string(),
            argv: argv.iter().map(ToString::to_string).collect(),
            entry: Some("an-entry".to_string()),
            behavior: None,
            step,
            ms: 0,
            truncated: false,
            hand: false,
        }
    }

    /// Where a pattern matched, for a ledger that can answer.
    fn held(ledger: &[Call], pattern: Option<&str>) -> Vec<usize> {
        tally(ledger, pattern, None).ok().unwrap()
    }

    fn ledger() -> Vec<Call> {
        vec![
            call("brew", &["install", "hello", "broken"], 2),
            call("killall", &["cfprefsd"], 3),
            call("killall", &["Dock"], 3),
            call("brew", &["install", "broken"], 6),
        ]
    }

    #[test]
    fn a_pattern_covers_a_longer_invocation_of_its_own_shape() {
        assert_eq!(held(&ledger(), Some("brew install")), [0, 3]);
    }

    /// A pattern never matches inside a word, so a package name on
    /// its own answers for nothing.
    #[test]
    fn a_pattern_never_matches_mid_string() {
        assert!(held(&ledger(), Some("broken")).is_empty());
        assert!(held(&ledger(), Some("brew inst")).is_empty());
    }

    #[test]
    fn a_query_with_no_pattern_holds_every_call() {
        assert_eq!(held(&ledger(), None).len(), 4);
    }

    #[test]
    fn the_batched_call_is_not_the_single_one() {
        assert!(count(&ledger(), Some("brew install broken"), 1).is_ok());
    }

    #[test]
    fn a_count_that_is_wrong_names_what_it_found() {
        let trouble = count(&ledger(), Some("brew install"), 1).unwrap_err();
        assert_eq!(
            trouble.happened,
            "the ledger holds 2 of them: `brew install hello broken`, `brew install broken`"
        );
        assert_eq!(trouble.expected, "the scenario expects 1");
    }

    /// A line the cap cut may have held the words the pattern wanted.
    /// The query says so rather than answering no.
    #[test]
    fn a_truncated_line_is_named_and_never_answered() {
        let mut cut = call("brew", &["install"], 2);
        cut.truncated = true;
        let trouble = tally(&[cut], Some("brew install broken"), None).unwrap_err();
        assert!(
            trouble.happened.contains("lost words to the line cap"),
            "{}",
            trouble.happened
        );
    }

    /// A pattern is matched element by element, so no word of it can
    /// spill into the next argument. The script `-e` carries is one
    /// element, spaces and all: a pattern reaches the elements before
    /// it and stops there.
    #[test]
    fn a_pattern_never_matches_across_an_argv_word() {
        let ledger = [call("osascript", &["-e", "tell app \"Finder\" to quit"], 2)];
        assert_eq!(held(&ledger, Some("osascript -e")), [0]);
        assert!(held(&ledger, Some("osascript -e tell")).is_empty());
        assert!(
            held(&ledger, Some("osascript -e tell app \"Finder\" to quit")).is_empty(),
            "a pattern spelled the words inside one argument"
        );
    }

    /// A line the cap cut before the step a query asks about cannot
    /// be the call that query is looking for, so it must not refuse
    /// the answer either.
    #[test]
    fn an_early_truncated_line_does_not_refuse_a_later_window() {
        let mut cut = call("brew", &["install"], 2);
        cut.truncated = true;
        assert!(unchanged(&[cut], Some("brew install broken"), 3).is_ok());
    }

    #[test]
    fn an_order_the_ledger_holds_is_no_trouble() {
        assert!(before(&ledger(), Some("killall cfprefsd"), "killall Dock").is_ok());
    }

    #[test]
    fn the_wrong_order_names_which_came_first() {
        let trouble = before(&ledger(), Some("killall Dock"), "killall cfprefsd").unwrap_err();
        assert_eq!(trouble.happened, "`killall cfprefsd` came first");
    }

    /// An order between two calls the ledger does not hold both of is
    /// an order about nothing.
    #[test]
    fn an_order_needs_both_sides() {
        let trouble = before(&ledger(), Some("killall Finder"), "killall Dock").unwrap_err();
        assert_eq!(trouble.happened, "one of them was never asked for");
    }

    #[test]
    fn a_pattern_asked_for_again_fails_unchanged_since() {
        let trouble = unchanged(&ledger(), Some("brew install"), 3).unwrap_err();
        assert_eq!(
            trouble.happened,
            "`brew install broken` was asked for again"
        );
    }

    #[test]
    fn a_pattern_last_asked_for_before_the_step_is_unchanged() {
        assert!(unchanged(&ledger(), Some("killall"), 3).is_ok());
    }

    #[test]
    fn a_call_after_the_step_fails_none_since() {
        let trouble = none(&ledger(), 3).unwrap_err();
        assert_eq!(
            trouble.happened,
            "`brew install broken` was asked for at step 6"
        );
    }

    #[test]
    fn a_quiet_ledger_after_the_step_is_no_trouble() {
        assert!(none(&ledger(), 6).is_ok());
    }

    /// What the scenario's own hand asked for is not what niwa asked
    /// for, and the ledger a query reads holds only the second.
    #[test]
    fn the_hands_own_calls_are_not_in_the_ledger_a_query_reads() {
        let mut byhand = call("brew", &["install", "hello"], 1);
        byhand.hand = true;
        let lines = [byhand, call("brew", &["install", "hello"], 2)]
            .iter()
            .map(|call| serde_json::to_string(call).unwrap() + "\n")
            .collect::<String>();
        let ledger = read(&lines).ok().unwrap();
        assert_eq!(ledger.len(), 1);
        assert_eq!(ledger[0].step, 2);
    }

    /// A tool with the given entry shapes, so `unknown` can read
    /// whether a pattern could ever begin one of its calls.
    fn tool(name: &str, shapes: &[&[crate::inventory::Word]]) -> Tool {
        Tool {
            name: name.to_string(),
            fixtures: std::collections::BTreeMap::new(),
            refusals: std::collections::BTreeMap::new(),
            knobs: Vec::new(),
            forward: None,
            interior: false,
            entries: shapes
                .iter()
                .enumerate()
                .map(|(index, argv)| crate::inventory::Entry {
                    name: format!("entry-{index}"),
                    cite: String::new(),
                    argv: argv.to_vec(),
                    answer: crate::inventory::Answer::Says(Vec::new()),
                })
                .collect(),
        }
    }

    fn literal(word: &str) -> crate::inventory::Word {
        crate::inventory::Word::Literal(word.to_string())
    }

    #[test]
    fn a_pattern_naming_no_tool_is_refused() {
        let git = [tool("git", &[&[literal("status")]])];
        let refused = unknown(Some("brew install"), &Check::Count(1), &git).unwrap();
        assert_eq!(
            refused,
            "\"brew install\" starts with no tool this machine holds"
        );
        let brew = [tool("brew", &[&[literal("install"), literal("broken")]])];
        assert!(unknown(Some("brew install"), &Check::Count(1), &brew).is_none());
    }

    /// A pattern that names a tool but begins no call any of that
    /// tool's entries makes is refused too: `count(0)` on it would be
    /// green whatever the run did.
    #[test]
    fn a_pattern_that_begins_no_call_is_refused() {
        let brew = [tool("brew", &[&[literal("install"), literal("hello")]])];
        let refused = unknown(Some("brew uninstall"), &Check::Count(0), &brew).unwrap();
        assert!(
            refused.contains("begins no call the brew contract makes"),
            "{refused}"
        );
        // The shape the entry does hold is answerable.
        assert!(unknown(Some("brew install"), &Check::Count(0), &brew).is_none());
    }

    /// Both sides of an order are patterns, and both are held to
    /// beginning a call.
    #[test]
    fn the_far_side_of_an_order_is_checked_too() {
        let killall = [tool(
            "killall",
            &[&[crate::inventory::Word::Rest {
                label: "names".to_string(),
                kind: crate::inventory::Kind::Any,
            }]],
        )];
        let check = Check::Before("killall Dock".to_string());
        assert!(unknown(Some("killall cfprefsd"), &check, &killall).is_none());
        let refused = unknown(Some("killall cfprefsd"), &check, &[tool("brew", &[])]).unwrap();
        assert!(refused.contains("killall cfprefsd"), "{refused}");
    }
}
