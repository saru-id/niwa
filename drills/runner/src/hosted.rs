//! The hosted-runner adapter: the facts that mark a job's own machine
//! disposable, and what one batch of cases is told about it.
//!
//! The tart adapter clones a machine and deletes it. Here there is
//! nothing to clone: the job is the machine, GitHub takes it away when
//! the job ends, and what the runner has to establish first is that
//! this is that machine and not somebody's laptop. So the five facts
//! below are read together, and every one of them has to hold.
//!
//! Four of them are strings in the environment, and a string in the
//! environment is a string anybody can export. The fifth is not: it is
//! read out of the machine's own account database, and it is what
//! closes that gap.
//!
//! The read is a function of a map and of two closures rather than of
//! this process, so both answers can be had on a computer that is
//! neither: a developer's Mac must never read as disposable, and a
//! hosted runner must.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The environment, as the marker reads it.
pub type Facts = BTreeMap<String, String>;

/// `GITHUB_ACTIONS=true`: something is running this inside a workflow.
const ACTIONS: &str = "GITHUB_ACTIONS";

/// `RUNNER_ENVIRONMENT=github-hosted`: the machine is GitHub's and not
/// a runner somebody registered from a computer of their own.
const ENVIRONMENT: &str = "RUNNER_ENVIRONMENT";

/// `RUNNER_TEMP`: the directory the job's own cleanup takes away. The
/// runner's corner goes under it, so it has to be there already.
const TEMP: &str = "RUNNER_TEMP";

/// The home a hosted macOS runner's account has. It is a fact and not
/// a default: a runner image that renamed the account is a machine
/// this adapter has never read, and the places below would be built
/// somewhere nobody checked.
pub const HOME: &str = "/Users/runner";

/// The operating system of the image the job is running on, as the
/// image itself records it. The churn list is keyed by it.
const IMAGE_OS: &str = "ImageOS";

/// The build of that image. Two runners of one `ImageOS` can be
/// different builds, and the ledger records which one a case ran on.
const IMAGE_VERSION: &str = "ImageVersion";

/// A machine the facts mark as disposable.
pub struct Marked {
    /// What a report says in place of a command to reach the machine
    /// again. There is nothing to reach: the runner goes when the job
    /// does.
    pub by: String,
    /// `$RUNNER_TEMP`, where the runner's own corner stands.
    pub temp: PathBuf,
    /// The account the job runs as.
    pub home: PathBuf,
    /// What the image says it is. The churn list is keyed by this, and
    /// the ledger records both.
    pub image_os: String,
    pub image_version: String,
}

/// This process's own environment, as the marker reads it.
pub fn environment() -> Facts {
    std::env::vars().collect()
}

/// How long the account database may take to answer. Two commands
/// that read a local database and print one line each; ten seconds is
/// far past either and ends one that wedged.
const ASKING: Duration = Duration::from_secs(10);

/// The home this machine's account database holds for the account this
/// process runs as.
///
/// The login name comes from the kernel and the home from the
/// directory service, so neither is anything a caller exported. It is
/// two commands because macOS answers the two questions in two places.
pub fn passwd() -> Result<PathBuf, String> {
    let named = asked("/usr/bin/id", &["-un"])?;
    let read = asked(
        "/usr/bin/dscl",
        &[".", "-read", &format!("/Users/{named}"), "NFSHomeDirectory"],
    )?;
    // dscl answers with the key and then the value: "NFSHomeDirectory:
    // /Users/runner".
    read.split_once(':')
        .map(|(_, home)| PathBuf::from(home.trim()))
        .filter(|home| home.is_absolute())
        .ok_or_else(|| {
            unmarked(&format!(
                "the account database answered \"{read}\" for {named}, which names no home"
            ))
        })
}

/// One command, and the one line it printed.
fn asked(program: &str, args: &[&str]) -> Result<String, String> {
    let mut command = std::process::Command::new(program);
    command.args(args);
    let transcript = crate::spawn::piped(command, None, ASKING)
        .map_err(|trouble| unmarked(&format!("{program} did not answer: {}", trouble.happened)))?;
    if transcript.code != 0 {
        return Err(unmarked(&format!("{program} exited {}", transcript.code)));
    }
    Ok(transcript.text.trim().to_string())
}

/// The machine these facts describe, or the fact that failed.
///
/// The facts are read in one order and the first one that fails is the
/// one reported, because a person fixing this fixes one thing. Nothing
/// here downgrades: a machine that fails a fact is refused and never
/// quietly run against a temporary directory instead.
///
/// `stands` answers whether a path is a directory, and `passwd` gives
/// the home the machine's own account database holds for the account
/// this process runs as. Both are passed in so that a synthetic
/// environment can be read on a computer where none of it is true.
pub fn marked(
    facts: &Facts,
    stands: &dyn Fn(&Path) -> bool,
    passwd: &dyn Fn() -> Result<PathBuf, String>,
) -> Result<Marked, String> {
    let held = |name: &str| facts.get(name).map(String::as_str);
    match held(ACTIONS) {
        Some("true") => {}
        Some(otherwise) => {
            return Err(unmarked(&format!(
                "{ACTIONS} is \"{otherwise}\", and a workflow sets it to \"true\""
            )));
        }
        None => {
            return Err(unmarked(&format!(
                "nothing sets {ACTIONS} here, and a workflow sets it to \"true\""
            )));
        }
    }
    match held(ENVIRONMENT) {
        Some("github-hosted") => {}
        // A self-hosted runner is a computer somebody owns and keeps.
        // It is named rather than lumped in with the rest, because it
        // is the one wrong answer that comes from a real runner.
        Some("self-hosted") => {
            return Err(unmarked(&format!(
                "{ENVIRONMENT} is \"self-hosted\", and a self-hosted runner is a computer somebody \
                 owns and does not throw away"
            )));
        }
        Some(otherwise) => {
            return Err(unmarked(&format!(
                "{ENVIRONMENT} is \"{otherwise}\", and a hosted runner sets it to \"github-hosted\""
            )));
        }
        None => {
            return Err(unmarked(&format!(
                "nothing sets {ENVIRONMENT} here, and a hosted runner sets it to \"github-hosted\""
            )));
        }
    }
    let temp = match held(TEMP) {
        Some(temp) if stands(Path::new(temp)) => PathBuf::from(temp),
        Some(temp) => {
            return Err(unmarked(&format!(
                "{TEMP} names {temp}, and no directory stands there"
            )));
        }
        None => {
            return Err(unmarked(&format!(
                "nothing sets {TEMP} here, and the runner's own corner stands under it"
            )));
        }
    };
    match held("HOME") {
        Some(HOME) => {}
        Some(otherwise) => {
            return Err(unmarked(&format!(
                "the process home is {otherwise}, and a hosted macOS runner's is {HOME}"
            )));
        }
        None => {
            return Err(unmarked(&format!(
                "nothing sets HOME here, and a hosted macOS runner's is {HOME}"
            )));
        }
    }
    // The fifth fact, and the only one no environment can spell. For
    // the account database to answer /Users/runner there has to be an
    // account on this machine whose home that is, which a laptop with
    // four variables exported does not have.
    let held_home = passwd()?;
    if held_home != Path::new(HOME) {
        return Err(unmarked(&format!(
            "the account this runs as has {} for a home, and a hosted runner's is {HOME}",
            held_home.display()
        )));
    }
    if !temp.starts_with(&held_home) {
        return Err(unmarked(&format!(
            "{TEMP} names {}, and the account this runs as has {} for a home",
            temp.display(),
            held_home.display()
        )));
    }
    let image_os = held(IMAGE_OS).unwrap_or_default().to_string();
    let image_version = held(IMAGE_VERSION).unwrap_or_default().to_string();
    Ok(Marked {
        by: reached(&image_os, &image_version),
        temp,
        home: PathBuf::from(HOME),
        image_os,
        image_version,
    })
}

/// What a report says where it would otherwise say how to reach the
/// machine again. A kept clone stands and answers; a runner is gone by
/// the time anybody reads the report, and the artifacts the job
/// uploaded are what answer instead.
fn reached(image_os: &str, image_version: &str) -> String {
    format!(
        "the hosted runner this job ran on ({}), which GitHub takes away with the job \u{b7} read \
         the artifacts the run uploaded",
        spoken(image_os, image_version)
    )
}

/// The image, as one phrase. A job that reported neither says so
/// rather than reading as a machine with an empty name.
pub fn spoken(image_os: &str, image_version: &str) -> String {
    match (image_os.is_empty(), image_version.is_empty()) {
        (true, _) => "an image that names neither ImageOS nor ImageVersion".to_string(),
        (false, true) => format!("{image_os}, at a version it does not name"),
        (false, false) => format!("{image_os} {image_version}"),
    }
}

/// Write one line where the job's own summary shows it.
///
/// A drift is a note and not a red, so it must land somewhere a person
/// reads without opening a log. Off a runner there is nowhere to put
/// it and nothing is written: this is the one place the adapter
/// touches a file the workflow owns.
pub fn summarised(line: &str) {
    use std::io::Write as _;
    let Some(at) = std::env::var_os(SUMMARY) else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(at)
    {
        let _ = writeln!(file, "{line}");
    }
}

/// The file a job writes its own summary into.
const SUMMARY: &str = "GITHUB_STEP_SUMMARY";

/// The four questions. Nothing has been built when this is read: the
/// facts are the first thing the tier asks for.
fn unmarked(happened: &str) -> String {
    format!(
        "\u{2717} reading the machine this batch would run on\n  \
         {happened}\n  \
         run the drills with --runner inside a GitHub-hosted macOS job, and without it anywhere \
         else\n  \
         nothing was touched"
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]
    #![allow(
        clippy::unnecessary_wraps,
        reason = "the marker takes an account database that may not answer, and these stand in for one"
    )]

    use super::*;

    /// Every path a synthetic environment names stands.
    fn anywhere(_: &Path) -> bool {
        true
    }

    /// Nothing stands anywhere, whatever a synthetic environment says.
    fn nowhere(_: &Path) -> bool {
        false
    }

    /// The account database of a hosted runner.
    fn runners_own() -> Result<PathBuf, String> {
        Ok(PathBuf::from(HOME))
    }

    /// The account database of a person's own Mac, which says what
    /// their account really is whatever their shell was told to
    /// export.
    fn somebodys_own() -> Result<PathBuf, String> {
        Ok(PathBuf::from("/Users/saru"))
    }

    fn hosted() -> Facts {
        [
            (ACTIONS, "true"),
            (ENVIRONMENT, "github-hosted"),
            (TEMP, "/Users/runner/work/_temp"),
            ("HOME", HOME),
            (IMAGE_OS, "macos15"),
            (IMAGE_VERSION, "20260801.1"),
        ]
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect()
    }

    fn without(name: &str) -> Facts {
        let mut facts = hosted();
        facts.remove(name);
        facts
    }

    fn set(name: &str, value: &str) -> Facts {
        let mut facts = hosted();
        facts.insert(name.to_string(), value.to_string());
        facts
    }

    /// The machine the batch tier is for: all five facts, together.
    #[test]
    fn a_hosted_runner_reads_as_disposable() {
        let marked = marked(&hosted(), &anywhere, &runners_own).unwrap();
        assert_eq!(marked.temp, Path::new("/Users/runner/work/_temp"));
        assert_eq!(marked.home, Path::new(HOME));
        assert_eq!(marked.image_os, "macos15");
        assert_eq!(marked.image_version, "20260801.1");
        assert!(
            marked.by.contains("takes away with the job"),
            "{}",
            marked.by
        );
    }

    /// The other direction, one fact at a time. A machine that fails
    /// any of them is refused, and the refusal names the fact, because
    /// that is the one thing a person has to go and look at.
    #[test]
    fn a_machine_that_fails_one_fact_is_refused_by_that_fact() {
        for (facts, named) in [
            (without(ACTIONS), "nothing sets GITHUB_ACTIONS"),
            (set(ACTIONS, "false"), "GITHUB_ACTIONS is \"false\""),
            (without(ENVIRONMENT), "nothing sets RUNNER_ENVIRONMENT"),
            (
                set(ENVIRONMENT, "self-hosted"),
                "a computer somebody owns and does not throw away",
            ),
            (without(TEMP), "nothing sets RUNNER_TEMP"),
            (without("HOME"), "nothing sets HOME"),
            (
                set("HOME", "/Users/saru"),
                "the process home is /Users/saru",
            ),
        ] {
            let refused = marked(&facts, &anywhere, &runners_own)
                .err()
                .unwrap_or_else(|| panic!("{named} is a refusal"));
            assert!(refused.contains(named), "{refused}");
            assert!(refused.contains("nothing was touched"), "{refused}");
        }
    }

    /// A developer's Mac reads as itself. The environment a person's
    /// shell holds names none of this, and the refusal is the first
    /// fact rather than a machine built somewhere unchecked.
    #[test]
    fn a_developers_machine_can_never_read_as_disposable() {
        let mut facts = Facts::new();
        facts.insert("HOME".to_string(), "/Users/saru".to_string());
        facts.insert("TERM".to_string(), "xterm-256color".to_string());
        let refused = marked(&facts, &anywhere, &runners_own).err().unwrap();
        assert!(refused.contains("nothing sets GITHUB_ACTIONS"), "{refused}");
    }

    /// The one fact no environment can spell. A person who exported
    /// every variable a runner sets, and made the directories to go
    /// with them, still runs as their own account, and the account
    /// database is what says so.
    #[test]
    fn a_machine_wearing_a_runners_environment_is_refused_by_its_own_account() {
        let refused = marked(&hosted(), &anywhere, &somebodys_own).err().unwrap();
        assert!(
            refused.contains("the account this runs as has /Users/saru for a home"),
            "{refused}"
        );
        assert!(refused.contains("nothing was touched"), "{refused}");
    }

    /// The account database is asked and may not answer. A machine
    /// that cannot say whose it is is refused like any other: nothing
    /// here downgrades.
    #[test]
    fn a_machine_whose_account_database_says_nothing_is_refused() {
        let refused = marked(&hosted(), &anywhere, &|| {
            Err(unmarked("the account database did not answer"))
        })
        .err()
        .unwrap();
        assert!(refused.contains("did not answer"), "{refused}");
    }

    /// The temporary directory is a directory that is there, not a
    /// name. A variable naming somewhere nobody made is a runner this
    /// adapter has not read.
    #[test]
    fn a_temporary_directory_that_is_not_there_is_refused() {
        let refused = marked(&hosted(), &nowhere, &runners_own).err().unwrap();
        assert!(refused.contains("no directory stands there"), "{refused}");
    }

    /// This computer, read for what it is.
    ///
    /// The synthetic maps above are the matrix; this is the one
    /// reading that is not synthetic. A developer's Mac fails a fact
    /// and the refusal names it, which is the whole of what stands
    /// between `--runner` and a scenario running against somebody's
    /// own home. The gate itself runs on a hosted runner, where the
    /// five facts hold and the places are the runner's.
    #[test]
    fn this_computer_is_read_for_what_it_is() {
        match marked(&environment(), &|path| path.is_dir(), &passwd) {
            Err(refused) => {
                assert!(
                    [ACTIONS, ENVIRONMENT, TEMP, "HOME"]
                        .iter()
                        .any(|fact| refused.contains(fact)),
                    "{refused}"
                );
                assert!(refused.contains("nothing was touched"), "{refused}");
            }
            Ok(held) => assert_eq!(held.home, Path::new(HOME)),
        }
    }

    /// An image that reports nothing about itself still reads as a
    /// machine, and says so where a report would name it.
    #[test]
    fn an_image_that_names_itself_is_spoken_and_one_that_does_not_says_so() {
        assert_eq!(spoken("macos15", "20260801.1"), "macos15 20260801.1");
        assert_eq!(
            spoken("macos15", ""),
            "macos15, at a version it does not name"
        );
        assert!(spoken("", "").contains("names neither"));
    }
}
