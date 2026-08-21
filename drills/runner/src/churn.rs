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

use crate::luau;

/// Where the frozen lists live, from the repository root.
pub const DIRECTORY: &str = "drills/churn";

const ID: &str = "churn";

/// The paths this image moves on its own, in file order.
///
/// A list nobody has harvested yet is no list, and that is not a
/// refusal: the harvest is what writes one, and it needs a machine to
/// run on before it can.
pub fn load(repo: &Path, image: &str) -> Result<Vec<String>, String> {
    let path = repo.join(DIRECTORY).join(format!("{image}.luau"));
    let Ok(source) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    read(&source)
}

/// Is a list frozen for this image?
pub fn frozen(repo: &Path, image: &str) -> bool {
    repo.join(DIRECTORY).join(format!("{image}.luau")).is_file()
}

/// Does this list cover the path?
///
/// A trailing slash covers the directory and everything under it,
/// which is how a cache whose file names are digests is named at all.
pub fn covers(held: &[String], path: &str) -> bool {
    held.iter().any(|held| {
        held.strip_suffix('/').map_or_else(
            || path == held,
            |directory| path == directory || path.starts_with(held),
        )
    })
}

/// The vocabulary a churn file runs in: a list, and the paths in it.
/// Each entry is a path and the mechanism that moves it, and the
/// reason is there so that nobody can widen the list without saying
/// what widened it.
fn read(source: &str) -> Result<Vec<String>, String> {
    let raised = |error: mlua::Error| luau::broke(ID, &error.to_string());
    let lua = luau::interpreter(ID).map_err(raised)?;
    let words = lua.create_table().map_err(raised)?;
    for word in ["churn", "moves"] {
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
    Ok(held)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    #[test]
    fn a_list_reads_into_its_paths() {
        let held = read(
            "return churn {\n\
             \tmoves { path = \"~/Library/Caches/\", why = \"the cache daemon\" },\n\
             \tmoves { path = \"~/.zsh_sessions\", why = \"zsh writes one per login\" },\n\
             }\n",
        )
        .unwrap();
        assert_eq!(held, ["~/Library/Caches/", "~/.zsh_sessions"]);
    }

    /// A path with no mechanism behind it is a law being widened
    /// quietly, which is the one thing this list must not allow.
    #[test]
    fn a_path_with_no_mechanism_is_refused() {
        let refused = read("return churn {\n\tmoves { path = \"~/x\", why = \"\" },\n}\n")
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

    /// An image nobody has harvested a list for yet has none, and
    /// that is not a refusal.
    #[test]
    fn an_image_with_no_list_yet_has_none() {
        let repo = tempfile::tempdir().unwrap();
        assert!(load(repo.path(), "factory-new").unwrap().is_empty());
        assert!(!frozen(repo.path(), "factory-new"));
    }
}
