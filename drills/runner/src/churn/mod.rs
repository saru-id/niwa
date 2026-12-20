//! `drills/churn/<image>.luau`: the paths an image's own operating
//! system moves while nothing else is running.
//!
//! It is the other of the two lists, and the two are kept apart on
//! purpose. `laws/carve.rs` names what niwa is allowed to leave
//! behind, and every entry there cites a claims matrix row. This names
//! what macOS writes on its own, and every entry here cites the
//! mechanism that writes it. A path that moved and is in neither list
//! is red, and it is never retried: a machine that moves under a law
//! is a fact about the image, not a flake.
//!
//! The list is harvested rather than written: `drills doctor --churn`
//! boots the pinned image, settles it, marks it, leaves it alone for
//! five minutes and marks it again. What moved is what goes here, and
//! it is frozen against the image pin because another image moves
//! other things.

use std::path::Path;

use mlua::Table;

use crate::images::{Image, Images};
use crate::luau;

/// Harvesting the churn list: booting a machine, marking it either side
/// of a quiet window, and reading what moved with nothing of ours going.
pub mod window;

/// Where the frozen lists live, from the repository root.
pub const DIRECTORY: &str = "drills/churn";

const ID: &str = "churn";

/// The paths this image moves on its own, in file order.
///
/// A real-world run refuses an image whose list nobody has harvested:
/// with no list every path the operating system moves reads as niwa's
/// work, and a law would fail on the wrong machine's behavior. The
/// harvest is what writes one, and `drills doctor --churn` is what
/// runs on an image that has none yet.
pub fn load(repo: &Path, images: &Images, image: &Image) -> Result<Vec<String>, String> {
    let path = repo.join(DIRECTORY).join(format!("{}.luau", image.churn));
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(luau::broke(
                ID,
                &format!(
                    "no list is frozen for the {} image at {}; harvest one with \
                     {} doctor --churn {}",
                    image.state,
                    path.display(),
                    crate::report::DRILLS,
                    image.state
                ),
            ));
        }
        // A list that is there and unreadable is not a list nobody
        // harvested. Reading it as an empty one would hand a law a
        // machine that moves under it.
        Err(error) => {
            return Err(luau::broke(
                ID,
                &format!("{} could not be read: {error}", path.display()),
            ));
        }
    };
    let (harvested, moves) = read(&source)?;
    unpinned(images, image, &harvested).map_or(Ok(moves), Err)
}

/// The list a runner image is held to, by the name it lives under.
///
/// It is keyed by `ImageOS` and by nothing finer. The build of an
/// image moves every few days and what the operating system writes on
/// its own does not move with it, so a list keyed by the build would
/// be a list nobody could keep harvested.
pub fn runner(image_os: &str) -> String {
    format!("runner-{image_os}")
}

/// The paths a hosted runner's image moves while nothing else is
/// running.
///
/// The tier refuses an operating system nobody has harvested a list
/// for, exactly as it refuses an image: with no list, everything the
/// runner writes on its own reads as niwa's work and a law fails on
/// the wrong machine's behavior.
pub fn hosted(repo: &Path, marked: &crate::hosted::Marked) -> Result<Vec<String>, String> {
    if marked.image_os.is_empty() {
        return Err(unharvested(
            "the runner names no ImageOS, and the list is keyed by it",
        ));
    }
    let file = runner(&marked.image_os);
    let path = repo.join(DIRECTORY).join(format!("{file}.luau"));
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        // A list nobody has harvested yet is a machine this tier
        // cannot judge on, and the way to get one is a job of its own
        // on a runner of this image. The harvest is a busy one: the
        // word is `runner`, which is what says the machine to read is
        // the one this process is on.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(unharvested(&format!(
                "no list is frozen for {} at {}",
                marked.image_os,
                path.display()
            )));
        }
        // A list that is there and unreadable is not a list nobody
        // harvested. Reading it as an empty one would hand a law a
        // machine that moves under it.
        Err(error) => {
            return Err(unharvested(&format!(
                "{} could not be read: {error}",
                path.display()
            )));
        }
    };
    let (harvested, moves) = read(&source)?;
    if harvested.image != marked.image_os {
        return Err(luau::broke(
            ID,
            &format!(
                "{} was harvested on {} and this runner is {}",
                path.display(),
                harvested.image,
                marked.image_os
            ),
        ));
    }
    Ok(moves)
}

/// The four questions, for a runner whose list is missing or will not
/// read. Nothing has been built when this is read: the list is taken
/// before the first case gets a home.
fn unharvested(happened: &str) -> String {
    crate::report::refusal(
        "reading what this runner moves on its own",
        happened,
        &format!(
            "harvest one with {} doctor --churn runner --busy on a runner of this image, freeze \
             what the operating system moved, and run the batch again",
            crate::report::DRILLS
        ),
    )
}

/// How far the runner image has moved past the list, when it has.
///
/// This is the other half of the boundary the laws draw. A path that
/// moved and no list names is a miss: the machine did something nobody
/// wrote down, and that is a red no second attempt may overturn. A
/// build that moved past the one the list was harvested on is a drift:
/// every path the list names still holds, and what changed is a number
/// in a header. A drift is a note, because a runner image is rebuilt
/// every few days and a list nobody could keep up with would be a
/// nightly that reds for a reason nobody can fix.
pub fn drift(repo: &Path, marked: &crate::hosted::Marked) -> Option<String> {
    let file = runner(&marked.image_os);
    let source = std::fs::read_to_string(repo.join(DIRECTORY).join(format!("{file}.luau"))).ok()?;
    let (harvested, _) = read(&source).ok()?;
    if harvested.at == marked.image_version {
        return None;
    }
    Some(format!(
        "{file}.luau was harvested on {} {} and this runner is {}",
        harvested.image, harvested.at, marked.image_version
    ))
}

/// The list a harvest starts from.
///
/// An image with none yet has an empty one, because the harvest is
/// what writes the first. `unseeded` asks for an empty one whatever
/// is frozen, which is how a list is read again from nothing rather
/// than only added to.
pub fn seed(
    repo: &Path,
    images: &Images,
    image: &Image,
    unseeded: bool,
) -> Result<Vec<String>, String> {
    if unseeded || !frozen(repo, &image.churn) {
        return Ok(Vec::new());
    }
    load(repo, images, image)
}

/// Is a list frozen for this image?
pub fn frozen(repo: &Path, image: &str) -> bool {
    repo.join(DIRECTORY).join(format!("{image}.luau")).is_file()
}

/// What the harvest a list came from says it ran on.
struct Harvested {
    /// The image, as its own world names it: a registry reference for
    /// a machine tart clones, an `ImageOS` for a hosted runner.
    image: String,
    /// What pins the machine under that name: a digest, or a runner
    /// image's version. A list names one of the two and never both,
    /// because the two are different machines to go and read.
    at: String,
}

/// Why this list is not this image's, if it is not.
///
/// A list is a reading of one image. Another image moves other
/// things, so a list that outlived the pin it was harvested against
/// is a law being held to a machine nobody read.
fn unpinned(images: &Images, image: &Image, harvested: &Harvested) -> Option<String> {
    let pinned = images.pinning(image)?;
    if harvested.image == image.reference && harvested.at == pinned {
        return None;
    }
    Some(luau::broke(
        ID,
        &format!(
            "the list was harvested on {} {} and {} pins {} {pinned}; harvest it again with \
             {} doctor --churn {}",
            harvested.image,
            harvested.at,
            crate::images::FILE,
            image.reference,
            crate::report::DRILLS,
            image.state
        ),
    ))
}

/// Does this list cover the path?
pub fn covers(held: &[String], path: &str) -> bool {
    held.iter().any(|held| covered(held, path))
}

/// Does one listed path cover this one?
///
/// A trailing slash covers the directory and everything under it,
/// which is how a cache whose file names are digests is named at all.
///
/// `laws/carve.rs` reads its own list with this. The two lists stay
/// apart, because one is what niwa may leave and the other is what
/// the operating system moves; the way a path is matched is the same
/// question in both, and one answer to it is enough.
pub fn covered(held: &str, path: &str) -> bool {
    held.strip_suffix('/').map_or_else(
        || path == held,
        |directory| path == directory || path.starts_with(held),
    )
}

/// The vocabulary a churn file runs in: a list, the harvest it came
/// from, and the paths in it. Each entry is a path and the mechanism
/// that moves it, and the reason is there so that nobody can widen
/// the list without saying what widened it.
fn read(source: &str) -> Result<(Harvested, Vec<String>), String> {
    let raised = |error: mlua::Error| luau::broke(ID, &error.to_string());
    let lua = luau::interpreter(ID).map_err(raised)?;
    let words = lua.create_table().map_err(raised)?;
    for word in ["churn", "moves", "harvested"] {
        words
            .set(
                word,
                lua.create_function(|_, held: Table| Ok(held))
                    .map_err(raised)?,
            )
            .map_err(raised)?;
    }
    let environment = luau::environment(&lua, words, ID).map_err(raised)?;
    let listed: Table = lua
        .load(source)
        .set_name("@churn.luau")
        .set_environment(environment)
        .call(())
        .map_err(raised)?;
    // The header is the whole of what says which machine was read.
    // A list without one is a list nobody can tie to an image.
    let header: Table = listed
        .get("harvested")
        .map_err(|error| luau::broke(ID, &format!("harvested: {error}")))?;
    luau::only(&header, &["image", "digest", "version"], "the harvest", ID)?;
    let named = |key: &str| {
        header
            .get::<Option<String>>(key)
            .map_err(|error| luau::broke(ID, &format!("the harvest: {key}: {error}")))
    };
    let at = match (named("digest")?, named("version")?) {
        (Some(digest), None) => digest,
        (None, Some(version)) => version,
        // A header naming both would let a list be read against
        // whichever of the two the reader happened to look at, and one
        // naming neither ties the list to no machine at all.
        _ => {
            return Err(luau::broke(
                ID,
                "the harvest names the image's digest or the runner image's version, and it names \
                 one of the two",
            ));
        }
    };
    let harvested = Harvested {
        image: luau::text(&header, "image", "the harvest", ID)?,
        at,
    };
    let mut held = Vec::new();
    for entry in listed.sequence_values::<Table>() {
        let entry = entry
            .map_err(|error| luau::broke(ID, &format!("an entry is not an entry: {error}")))?;
        luau::only(&entry, &["path", "why"], "an entry", ID)?;
        let path = luau::text(&entry, "path", "an entry", ID)?;
        // The reason is what keeps the list honest. A path with no
        // mechanism behind it is a law being widened quietly.
        let why = luau::text(&entry, "why", &format!("the entry for {path}"), ID)?;
        if why.trim().is_empty() {
            return Err(luau::broke(
                ID,
                &format!(
                    "{path} names no mechanism, and every path here names the one that moves it"
                ),
            ));
        }
        held.push(path);
    }
    Ok((harvested, held))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    const DIGEST: &str = "sha256:57a83b1b52f928f5b11b0963927178fd6c4cac52c315279f227c27cc5ab81587";

    fn listed(body: &str) -> String {
        format!(
            "return churn {{\n\
             \tharvested = harvested {{ image = \"ghcr.io/cirruslabs/macos-sequoia-vanilla\", \
             digest = \"{DIGEST}\" }},\n{body}}}\n"
        )
    }

    #[test]
    fn a_list_reads_into_its_paths() {
        let (harvested, held) = read(&listed(
            "\tmoves { path = \"~/Library/Caches/com.apple.helpd/\", why = \"helpd reindexes\" },\n\
             \tmoves { path = \"~/.zsh_sessions\", why = \"zsh writes one per login\" },\n",
        ))
        .unwrap();
        assert_eq!(
            held,
            ["~/Library/Caches/com.apple.helpd/", "~/.zsh_sessions"]
        );
        assert_eq!(harvested.at, DIGEST);
    }

    /// A list is a reading of one image, so it says which one, and a
    /// list that says nothing is refused before a law reads it.
    #[test]
    fn a_list_that_names_no_harvest_is_refused() {
        let refused = read("return churn {\n\tmoves { path = \"~/x\", why = \"a daemon\" },\n}\n")
            .err()
            .unwrap();
        assert!(refused.contains("harvested"), "{refused}");
    }

    /// The list the drills ship reads back, and every one of them is
    /// tied to the image it was harvested on.
    #[test]
    fn the_frozen_lists_agree_with_the_images_they_were_harvested_on() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        for image in images.all() {
            assert!(
                load(repo, &images, image).is_ok(),
                "the {} list does not read back",
                image.state
            );
        }
    }

    /// A list that outlived the pin it was harvested against is a law
    /// held to a machine nobody read.
    #[test]
    fn a_list_harvested_on_another_image_is_refused() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        let image = images.state("factory-new").unwrap();
        let refused = unpinned(
            &images,
            image,
            &Harvested {
                image: image.reference.clone(),
                at: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                    .to_string(),
            },
        )
        .unwrap();
        assert!(refused.contains("harvest it again"), "{refused}");
    }

    /// A list names the image's digest or the runner image's version,
    /// and it names one of the two. A header naming both could be read
    /// against whichever the reader looked at first, and one naming
    /// neither ties the list to no machine at all.
    #[test]
    fn a_harvest_names_one_pin_and_only_one() {
        let header =
            |named: &str| format!("return churn {{\n\tharvested = harvested {{ {named} }},\n}}\n");
        assert!(read(&header("image = \"macos15\", version = \"20260801.1\"")).is_ok());
        for named in [
            "image = \"macos15\"",
            "image = \"macos15\", digest = \"sha256:00\", version = \"20260801.1\"",
        ] {
            let refused = read(&header(named)).err().unwrap();
            assert!(refused.contains("names one of the two"), "{refused}");
        }
    }

    /// The two halves of the boundary. A runner image at a build past
    /// the one the list was harvested on is a drift, which is a note.
    /// A path the list does not name is a miss, and the laws are where
    /// that stays red.
    #[test]
    fn a_build_past_the_header_is_a_note_and_a_path_nobody_named_is_not() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(DIRECTORY)).unwrap();
        std::fs::write(
            repo.path().join(DIRECTORY).join("runner-macos15.luau"),
            "return churn {\n\tharvested = harvested { image = \"macos15\", version = \
             \"20260801.1\" },\n\tmoves { path = \"~/.zsh_sessions\", why = \"zsh writes one \
             per login\" },\n}\n",
        )
        .unwrap();
        let marked = |version: &str| crate::hosted::Marked {
            by: String::new(),
            temp: std::path::PathBuf::new(),
            home: std::path::PathBuf::from(crate::hosted::HOME),
            image_os: "macos15".to_string(),
            image_version: version.to_string(),
        };
        assert!(drift(repo.path(), &marked("20260801.1")).is_none());
        let noted = drift(repo.path(), &marked("20260815.2")).unwrap();
        assert!(noted.contains("this runner is 20260815.2"), "{noted}");
        // The list still reads back and still holds its paths: a
        // drift moves a number in a header and nothing else.
        let held = hosted(repo.path(), &marked("20260815.2")).unwrap();
        assert_eq!(held, ["~/.zsh_sessions"]);
        assert!(!covers(&held, "~/Library/Caches/com.apple.helpd"));
    }

    /// An operating system nobody has harvested a list for is refused
    /// exactly as an image with no list is: everything the machine
    /// writes on its own would otherwise read as niwa's work.
    #[test]
    fn a_runner_with_no_list_for_its_image_is_refused() {
        let repo = tempfile::tempdir().unwrap();
        let marked = crate::hosted::Marked {
            by: String::new(),
            temp: std::path::PathBuf::new(),
            home: std::path::PathBuf::from(crate::hosted::HOME),
            image_os: "macos15".to_string(),
            image_version: "20260801.1".to_string(),
        };
        let refused = hosted(repo.path(), &marked).err().unwrap();
        assert!(refused.contains("drills -- doctor --churn"), "{refused}");
        assert_eq!(runner("macos15"), "runner-macos15");
    }

    /// A path with no mechanism behind it is a law being widened
    /// quietly, which is the one thing this list must not allow.
    #[test]
    fn a_path_with_no_mechanism_is_refused() {
        let refused = read(&listed("\tmoves { path = \"~/x\", why = \"\" },\n"))
            .err()
            .unwrap();
        assert!(refused.contains("names no mechanism"), "{refused}");
    }

    #[test]
    fn a_trailing_slash_covers_what_is_under_it() {
        let held = [
            "~/Library/Caches/".to_string(),
            "~/.zsh_history".to_string(),
        ];
        assert!(covers(&held, "~/Library/Caches"));
        assert!(covers(&held, "~/Library/Caches/com.apple.x/a"));
        assert!(covers(&held, "~/.zsh_history"));
        assert!(!covers(&held, "~/.zsh_history.bak"));
        assert!(!covers(&held, "~/Library/Preferences/x"));
    }

    /// A run refuses an image nobody has harvested a list for: with
    /// no list, everything the operating system moves reads as
    /// niwa's. The harvest is the one thing that may start from none.
    #[test]
    fn an_image_with_no_list_yet_is_refused_a_run_and_harvested_from_nothing() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        let image = images.state("factory-new").unwrap();
        let empty = tempfile::tempdir().unwrap();
        assert!(!frozen(empty.path(), &image.churn));
        let refused = load(empty.path(), &images, image).err().unwrap();
        assert!(refused.contains("drills -- doctor --churn"), "{refused}");
        assert!(
            seed(empty.path(), &images, image, false)
                .unwrap()
                .is_empty()
        );
        // An image that has one is read again from nothing when the
        // harvest is asked for a clean window.
        assert!(seed(repo, &images, image, true).unwrap().is_empty());
        assert!(!seed(repo, &images, image, false).unwrap().is_empty());
    }
}
