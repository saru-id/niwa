//! `drills doctor`: what this computer has to be before a real-world
//! run means anything.
//!
//! A real-world scenario costs minutes and a guest. A run that starts
//! on a computer with the wrong tart, no image, no room on the disk or
//! yesterday's clones still standing fails somewhere in the middle and
//! reports it as niwa's fault. Every check here is one of those, asked
//! before anything boots.
//!
//! Two of the checks cannot be made without booting a guest, and this
//! file says so by name rather than leaving them out. A doctor that
//! quietly checked four things and printed a clean bill would be
//! claiming six.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use crate::images::{Images, STAMP};
use crate::vm;

/// How long one reading of this computer may take. `tart list` walks
/// the image store and `df` asks the kernel; thirty seconds is far
/// past either and ends a tart that has wedged.
const ASK: Duration = Duration::from_secs(30);

/// What one check found.
enum Found {
    /// It holds, and this is the one line that says so.
    Well(String),
    /// It does not, in the four questions.
    Ill(String),
    /// It cannot be asked on this computer yet, and this is why.
    Unasked { check: String, why: String },
}

/// Read this computer, and say whether a real-world run could mean
/// anything on it.
pub fn run(repo: &Path) -> ExitCode {
    let mut found = Vec::new();
    let images = match Images::load(repo) {
        Ok(images) => images,
        Err(refusal) => {
            eprintln!("{}", unread(&refusal));
            return ExitCode::FAILURE;
        }
    };
    // The version comes first, and the list is read once for the two
    // checks that read it: a tart that is not the pinned one is a
    // reason to doubt everything under it.
    found.push(version());
    match machines() {
        Ok(machines) => {
            found.extend(present(&images, repo, &machines));
            found.push(standing(&machines));
        }
        Err(refusal) => found.push(Found::Ill(refusal)),
    }
    found.push(room());
    found.push(gate());
    found.push(witness(&images));

    let mut ill = 0usize;
    let mut unasked = 0usize;
    for held in &found {
        match held {
            Found::Well(line) => println!("{line}"),
            Found::Ill(report) => {
                ill += 1;
                println!("{report}");
            }
            Found::Unasked { check, why } => {
                unasked += 1;
                println!("· {check} · not yet checkable on this machine");
                println!("  {why}");
            }
        }
    }
    println!(
        "{} check{} · {ill} failed · {unasked} not yet checkable",
        found.len(),
        if found.len() == 1 { "" } else { "s" }
    );
    if ill == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The stamp a derived image's recipe has to leave inside the guest.
///
/// The recipe runs in the guest and cannot compute it: half of it is
/// the digest of the base image, which only the host knows. So the
/// host prints it and the person building the image hands it over.
pub fn stamp(repo: &Path, state: &str) -> ExitCode {
    match Images::load(repo).and_then(|images| images.stamp(repo, state)) {
        Ok(stamp) => {
            print!("{stamp}");
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!("{}", unread(&refusal));
            ExitCode::FAILURE
        }
    }
}

/// Check 1: the tool the whole tier is built on, at the version its
/// argv was written against.
fn version() -> Found {
    let doing = "checking the version of tart";
    let Ok(transcript) = crate::spawn::piped(vm::tart(&vm::version()), None, ASK) else {
        return Found::Ill(refusal(
            doing,
            "tart did not run; nothing on the PATH answers to that name",
            "install it with brew install cirruslabs/cli/tart",
        ));
    };
    let spoken = vm::spoken(&transcript.text);
    if transcript.code != 0 {
        return Found::Ill(refusal(
            doing,
            &format!("tart exited {} · {spoken}", transcript.code),
            "run tart --version by hand and fix what it says",
        ));
    }
    if spoken != vm::PIN {
        return Found::Ill(refusal(
            doing,
            &format!(
                "tart is {spoken}, and the drills are written against {}",
                vm::PIN
            ),
            "install the pinned version, or move the pin in drills/runner/src/vm.rs and read the argv it builds",
        ));
    }
    Found::Well(format!(
        "✓ tart · {spoken} · the version the drills are written against"
    ))
}

/// Check 2: every base state a scenario may name has its image here.
///
/// A derived image is present or absent like any other, and that is
/// all this computer can say about it: what makes it the right one is
/// a stamp inside the guest, and reading that needs a boot.
fn present(images: &Images, repo: &Path, machines: &[vm::Listed]) -> Vec<Found> {
    let mut found = Vec::new();
    for image in images.all() {
        let name = image.name();
        let doing = format!("checking that the {} image is on this machine", image.state);
        if !vm::holds(machines, &name) {
            let next = image.recipe.as_ref().map_or_else(
                || format!("pull it with tart pull {name}"),
                |recipe| format!("build it once, the way {recipe} says at the top of the file"),
            );
            found.push(Found::Ill(refusal(
                &doing,
                &format!("no image on this machine is called {name}"),
                &next,
            )));
            continue;
        }
        found.push(Found::Well(format!(
            "✓ image · {} · {name} is here · reached as {} · churn {}",
            image.state, image.user, image.churn
        )));
        let Some(recipe) = &image.recipe else {
            continue;
        };
        // The digest is the whole pin for an image from a registry, so
        // its name being here is the check. A derived image has no
        // digest, and the stamp that stands in for one is inside it.
        let why = match images.stamp(repo, &image.state) {
            Ok(wanted) => format!(
                "{STAMP} is inside the guest, and reading it needs a boot · {recipe} has to have left: {}",
                wanted.replace('\n', " · ").trim_end_matches(" · ")
            ),
            Err(refusal) => refusal,
        };
        found.push(Found::Unasked {
            check: format!("the {} image's stamp", image.state),
            why,
        });
    }
    found
}

/// Check 3: room for the guests.
fn room() -> Found {
    let doing = "checking the disk against the real-world budget";
    let store = store();
    let Ok(transcript) = crate::spawn::piped(df(&store), None, ASK) else {
        return Found::Ill(refusal(
            doing,
            "df did not run",
            "run df -k on the tart store by hand and fix what it says",
        ));
    };
    let spare = match spare(&transcript.text) {
        Ok(spare) => spare,
        Err(happened) => {
            return Found::Ill(refusal(
                doing,
                &happened,
                "run df -k on the tart store by hand and read what it says",
            ));
        }
    };
    if spare < vm::BUDGET_GB {
        return Found::Ill(refusal(
            doing,
            &format!(
                "{} holds {spare} GB, and the real-world tier is budgeted {} GB",
                store.display(),
                vm::BUDGET_GB
            ),
            "make room, or take an image this tier no longer runs on off the machine with tart delete",
        ));
    }
    Found::Well(format!(
        "✓ disk · {spare} GB free under {} · the tier is budgeted {} GB",
        store.display(),
        vm::BUDGET_GB
    ))
}

/// Check 4: clones from an earlier run.
///
/// One left running holds a place among the two guests macOS allows,
/// and every one of them holds disk. A run that met either would fail
/// in the middle and blame the scenario it was on.
fn standing(machines: &[vm::Listed]) -> Found {
    let left = vm::leftovers(machines);
    if left.is_empty() {
        return Found::Well("✓ machines · no drill clone is left standing".to_string());
    }
    let named: Vec<String> = left
        .iter()
        .map(|held| {
            format!(
                "{} ({} GB, {})",
                held.name,
                held.size,
                if held.running { "running" } else { "stopped" }
            )
        })
        .collect();
    Found::Ill(refusal(
        "checking for clones an earlier run left behind",
        &format!(
            "{} of them {} still here: {}",
            left.len(),
            if left.len() == 1 { "is" } else { "are" },
            named.join(", ")
        ),
        "read the one you meant to keep, then take each away with tart delete <name>",
    ))
}

/// Check 5: the Local Network permission, which has no interface to
/// ask about.
fn gate() -> Found {
    Found::Unasked {
        check: "the Local Network permission".to_string(),
        why: "macOS offers no way to read the grant, so the only reading is operational: a clone \
              that takes a DHCP lease and then refuses port 22 at once is the gate, and telling \
              that apart from a guest still booting needs a boot"
            .to_string(),
    }
}

/// Check 6: the boot that proves the pinned image answers the things
/// the catalog stands on.
///
/// The build each image is pinned to is named here because that boot
/// is what reads one. An image with no build pinned yet says so: a
/// number nobody read is not a pin, and a doctor that printed one
/// would be claiming a reading nothing made.
fn witness(images: &Images) -> Found {
    let builds: Vec<String> = images
        .all()
        .iter()
        .map(|image| {
            image.build.as_ref().map_or_else(
                || format!("{} pins no build yet", image.state),
                |build| format!("{} has to report {build}", image.state),
            )
        })
        .collect();
    Found::Unasked {
        check: "the witness boot".to_string(),
        why: format!(
            "key-only ssh, passwordless sudo, a live GUI session, the guest's own build and the \
             payload share are all properties of a running guest, and nothing on this side of a \
             boot can read one · {}",
            builds.join(", ")
        ),
    }
}

/// Every machine this computer holds, image and clone alike.
fn machines() -> Result<Vec<vm::Listed>, String> {
    let doing = "reading the machines on this computer";
    let transcript = crate::spawn::piped(vm::tart(&vm::list()), None, ASK).map_err(|_| {
        refusal(
            doing,
            "tart did not run; nothing on the PATH answers to that name",
            "install it with brew install cirruslabs/cli/tart",
        )
    })?;
    if transcript.code != 0 {
        return Err(refusal(
            doing,
            &format!("tart list exited {}", transcript.code),
            "run tart list by hand and fix what it says",
        ));
    }
    vm::listed(&transcript.text)
        .map_err(|happened| refusal(doing, &happened, "run tart list --format json by hand"))
}

/// Where tart keeps its images and clones. `TART_HOME` moves the
/// store, and the disk this tier needs is the disk under the store
/// rather than the one under the checkout.
fn store() -> PathBuf {
    std::env::var_os("TART_HOME").map_or_else(
        || {
            std::env::var_os("HOME").map_or_else(
                || PathBuf::from("/"),
                |home| PathBuf::from(home).join(".tart"),
            )
        },
        PathBuf::from,
    )
}

/// `df -k <path>`, in blocks of a thousand and twenty-four, because a
/// human-readable column is a screen and not an interface.
fn df(store: &Path) -> std::process::Command {
    let mut spawned = std::process::Command::new("/bin/df");
    spawned.arg("-k").arg(store);
    spawned
}

/// How many gigabytes are free where tart keeps its machines.
///
/// The fourth column of df's second line is what is available, in
/// blocks of a thousand and twenty-four. A mount point holding a
/// space is why the columns are counted from the left and never from
/// the right.
fn spare(printed: &str) -> Result<u64, String> {
    let row = printed
        .lines()
        .nth(1)
        .ok_or_else(|| "df printed no filesystem at all".to_string())?;
    let available = row
        .split_ascii_whitespace()
        .nth(3)
        .ok_or_else(|| format!("df printed a row this cannot read: {row}"))?;
    available
        .parse::<u64>()
        .map(|blocks| blocks / (1024 * 1024))
        .map_err(|_| format!("df named {available} blocks free, which is no number"))
}

/// The four questions, in order. Nothing doctor reads is changed by
/// reading it, so the fourth answer is the same every time.
fn refusal(doing: &str, happened: &str, next: &str) -> String {
    format!("✗ {doing}\n  {happened}\n  {next}\n  nothing was touched")
}

/// The pins are the whole list of machines a scenario may ask for, so
/// a doctor that could not read them has nothing to report.
fn unread(detail: &str) -> String {
    refusal(
        "reading the images a real-world drill runs on",
        detail,
        "check the file against drills/images.luau, then run drills doctor again",
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// What `df -k` prints for the volume tart's store sits on. The
    /// columns past the fourth differ between filesystems, and the
    /// last one is a path that may hold a space, so the reading counts
    /// from the left.
    const DF: &str = "Filesystem   1024-blocks      Used Available Capacity iused      ifree %iused  Mounted on\n\
                      /dev/disk3s1   971350180 107706836 816753612    12%  878016 8167536120    0%   /System/Volumes/Data\n";

    #[test]
    fn the_free_space_is_the_fourth_column_in_gigabytes() {
        assert_eq!(spare(DF).unwrap(), 778);
    }

    /// A df that answered with nothing, or with something else, is a
    /// refusal: reporting nought gigabytes free would fail the check
    /// for the wrong reason, and reporting plenty would pass it for
    /// one.
    #[test]
    fn a_df_that_cannot_be_read_is_a_refusal() {
        assert!(spare("Filesystem\n").is_err());
        assert!(spare("Filesystem\n/dev/disk3s1 971350180\n").is_err());
        assert!(spare("Filesystem\na b c not-a-number e\n").is_err());
    }

    /// `df` is asked in blocks rather than in the column a person
    /// reads, and it is asked about the store rather than the
    /// checkout.
    #[test]
    fn the_disk_is_asked_about_where_tart_keeps_its_machines() {
        let spawned = df(Path::new("/Users/saru/.tart"));
        let argv: Vec<String> = spawned
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(spawned.get_program(), "/bin/df");
        assert_eq!(argv, ["-k", "/Users/saru/.tart"]);
    }

    /// A clone from an earlier run is red with its size and its
    /// state, because a run that met one would fail in the middle and
    /// blame the scenario it was on.
    #[test]
    fn a_leftover_clone_is_named_with_its_size_and_its_state() {
        let machines = vm::listed(
            r#"[{ "State": "running", "Source": "local", "Disk": 50,
                  "Name": "drill-four-answers-7", "Size": 4, "Running": true }]"#,
        )
        .unwrap();
        let Found::Ill(report) = standing(&machines) else {
            panic!("a leftover is red");
        };
        assert!(
            report.contains("drill-four-answers-7 (4 GB, running)"),
            "{report}"
        );
        assert!(report.contains("tart delete <name>"), "{report}");
    }

    #[test]
    fn a_computer_with_no_clones_left_is_one_green_line() {
        let Found::Well(line) = standing(&[]) else {
            panic!("no leftovers is green");
        };
        assert_eq!(line, "✓ machines · no drill clone is left standing");
    }

    /// The two checks that need a guest are named and never left out.
    /// A doctor that quietly made four checks and printed a clean
    /// bill would be claiming six.
    #[test]
    fn the_checks_that_need_a_boot_say_so_by_name() {
        let images = Images::load(Path::new(crate::REPO)).unwrap();
        for held in [gate(), witness(&images)] {
            let Found::Unasked { check, why } = held else {
                panic!("a check that needs a boot is neither green nor red");
            };
            assert!(!check.is_empty());
            assert!(why.contains("boot"), "{why}");
        }
    }

    /// A derived image is present or absent like any other, and the
    /// stamp that says it is the right one is named as a reading this
    /// computer cannot make.
    #[test]
    fn a_derived_image_that_is_here_still_owes_its_stamp() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        let machines = vm::listed(
            r#"[{ "State": "stopped", "Source": "local", "Disk": 50,
                  "Name": "niwa-lived-in-sequoia", "Size": 41, "Running": false }]"#,
        )
        .unwrap();
        let found = present(&images, repo, &machines);
        let stamped = found
            .iter()
            .find_map(|held| match held {
                Found::Unasked { check, why } if check.contains("lived-in") => Some(why.clone()),
                _ => None,
            })
            .unwrap();
        assert!(stamped.contains(STAMP), "{stamped}");
        assert!(stamped.contains("recipe sha256:"), "{stamped}");
    }

    /// An image nobody pulled is red, and the four questions name the
    /// command that puts it here.
    #[test]
    fn an_image_that_is_not_here_names_how_to_get_it() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        let reports: Vec<String> = present(&images, repo, &[])
            .into_iter()
            .filter_map(|held| match held {
                Found::Ill(report) => Some(report),
                _ => None,
            })
            .collect();
        assert_eq!(reports.len(), 2);
        assert!(reports[0].contains("tart pull ghcr.io/"), "{}", reports[0]);
        assert!(
            reports[1].contains("drills/images/lived-in.sh"),
            "{}",
            reports[1]
        );
    }
}
