//! What a machine holds, at one moment, and what changed between two
//! of them.
//!
//! A mark is taken after every step. The laws are diffs between two
//! marks, so this module is the one place that decides what counts as
//! part of the machine at all.
//!
//! Timestamps and inode numbers are deliberately left out. They move
//! on their own, and rewriting a file with the bytes it already held
//! is not a change any claims row forbids: a law that failed on an
//! mtime would be stricter than C01-01.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

/// One machine, keyed by the path as a report spells it.
pub type Mark = BTreeMap<String, Entry>;

/// The four places a scenario's machine lives, and how each is
/// spelled. `root/tmp` is left out because atomic writes churn it by
/// design, and `root/drill` because the ledger is the observer's, not
/// the machine's.
const ROOTS: [(&str, &str); 4] = [
    ("home", "~"),
    ("bin", "[bin]"),
    ("brew", "[brew]"),
    ("managed", "[managed]"),
];

/// One path, as it stood.
#[derive(PartialEq, Eq)]
pub struct Entry {
    /// The permission bits only. The kind lives in `held`.
    mode: u32,
    held: Held,
}

/// What stands at a path. A file is remembered by its digest rather
/// than its bytes, so no rendered diff can carry a secret's plaintext
/// (C09-11).
#[derive(PartialEq, Eq)]
enum Held {
    Dir,
    File { size: u64, sha: String },
    Link { target: String },
}

impl Held {
    /// The word a change of kind reads with.
    const fn kind(&self) -> &'static str {
        match self {
            Self::Dir => "dir",
            Self::File { .. } => "file",
            Self::Link { .. } => "symlink",
        }
    }
}

/// One difference between two marks.
pub enum Change {
    Added(String),
    Removed(String),
    Changed { path: String, how: String },
}

impl Change {
    /// The path this change is about, for the carve-outs to filter on.
    pub fn path(&self) -> &str {
        match self {
            Self::Added(path) | Self::Removed(path) | Self::Changed { path, .. } => path,
        }
    }

    /// The change as a report spells it.
    pub fn spoken(&self) -> String {
        match self {
            Self::Added(path) => format!("+ {path}"),
            Self::Removed(path) => format!("- {path}"),
            Self::Changed { path, how } => format!("~ {path} · {how}"),
        }
    }
}

/// Everything the machine holds under the four roots.
pub fn take(root: &Path) -> Result<Mark, String> {
    let mut mark = Mark::new();
    for (directory, shown) in ROOTS {
        walk(&root.join(directory), shown, &mut mark)?;
    }
    Ok(mark)
}

/// One directory and everything under it. A symlink is recorded by
/// its target and never followed, which is the stance `expect.file`
/// already takes.
fn walk(place: &Path, shown: &str, mark: &mut Mark) -> Result<(), String> {
    let listed = match std::fs::read_dir(place) {
        Ok(listed) => listed,
        // A root a scenario never made is a machine holding nothing
        // there, not a machine that could not be read.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{} could not be read: {error}", place.display())),
    };
    for found in listed {
        let found =
            found.map_err(|error| format!("{} could not be read: {error}", place.display()))?;
        let path = found.path();
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
        // A name a mark could only spell lossily would collapse two
        // paths into one key, and a law would then read a change that
        // never happened. Nothing niwa writes is named outside UTF-8,
        // so meeting one is a surprise worth a red gate.
        let Some(name) = found
            .file_name()
            .to_str()
            .map(|name| format!("{shown}/{name}"))
        else {
            return Err(format!("{} is not named in UTF-8", path.display()));
        };
        let mode = meta.permissions().mode() & 0o7777;
        let held = if meta.is_symlink() {
            let target = std::fs::read_link(&path)
                .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
            let Some(target) = target.to_str() else {
                return Err(format!("{} points outside UTF-8", path.display()));
            };
            Held::Link {
                target: target.to_string(),
            }
        } else if meta.is_dir() {
            walk(&path, &name, mark)?;
            Held::Dir
        } else if meta.is_file() {
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
            Held::File {
                size: meta.len(),
                sha: digest(&bytes),
            }
        } else {
            // A pipe or a socket would be read forever. Nothing niwa
            // does makes one, so meeting one is a surprise worth a
            // red gate rather than a hang.
            return Err(format!(
                "{} is neither a file nor a directory",
                path.display()
            ));
        };
        mark.insert(name, Entry { mode, held });
    }
    Ok(())
}

/// What one mark holds that the other does not, in path order.
pub fn diff(before: &Mark, after: &Mark) -> Vec<Change> {
    let mut changes = Vec::new();
    for (path, was) in before {
        match after.get(path) {
            None => changes.push(Change::Removed(path.clone())),
            Some(now) if now == was => {}
            Some(now) => changes.push(Change::Changed {
                path: path.clone(),
                how: how(was, now),
            }),
        }
    }
    for path in after.keys() {
        if !before.contains_key(path) {
            changes.push(Change::Added(path.clone()));
        }
    }
    changes.sort_by(|one, other| one.path().cmp(other.path()));
    changes
}

/// How one path differs. A kind that changed answers for the whole
/// entry: the mode and the contents of a file and of the symlink that
/// replaced it are not comparable.
fn how(was: &Entry, now: &Entry) -> String {
    if was.held.kind() != now.held.kind() {
        return format!("{} → {}", was.held.kind(), now.held.kind());
    }
    let mut told = Vec::new();
    if was.mode != now.mode {
        told.push(format!("mode {:o} → {:o}", was.mode, now.mode));
    }
    // The kinds are the same by here, so what differs is what the
    // kind holds: a file's bytes, or a link's target.
    if was.held != now.held {
        told.push(match now.held {
            Held::Link { .. } => "target".to_string(),
            Held::Dir | Held::File { .. } => "content".to_string(),
        });
    }
    told.join(" · ")
}

/// The diff as a person reads it, one change per line.
pub fn render(changes: &[Change]) -> String {
    let mut rendered = String::new();
    for change in changes {
        let _ = writeln!(rendered, "{}", change.spoken());
    }
    rendered
}

/// sha256, hex, the same digest niwa's own acknowledgements use.
fn digest(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let hash = sha2::Sha256::digest(bytes);
    let mut rendered = String::with_capacity(64);
    for byte in hash {
        let _ = write!(rendered, "{byte:02x}");
    }
    rendered
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;
    use std::path::PathBuf;

    /// A machine with a home holding one file, one directory and one
    /// symlink.
    fn machine() -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        std::fs::create_dir_all(home.join(".config/niwa")).unwrap();
        std::fs::write(home.join(".zshrc"), "export PATH=/bin\n").unwrap();
        std::os::unix::fs::symlink("../elsewhere", home.join(".vimrc")).unwrap();
        (root, home)
    }

    #[test]
    fn a_tree_nothing_touched_is_the_same_mark() {
        let (root, _) = machine();
        let before = take(root.path()).unwrap();
        let after = take(root.path()).unwrap();
        assert!(diff(&before, &after).is_empty());
    }

    /// A rewrite with the bytes that were already there is not a
    /// change any row forbids, so the mark must not see one.
    #[test]
    fn rewriting_the_same_bytes_is_not_a_change() {
        let (root, home) = machine();
        let before = take(root.path()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::write(home.join(".zshrc"), "export PATH=/bin\n").unwrap();
        assert!(render(&diff(&before, &take(root.path()).unwrap())).is_empty());
    }

    #[test]
    fn a_root_the_scenario_never_made_holds_nothing() {
        let root = tempfile::tempdir().unwrap();
        assert!(take(root.path()).unwrap().is_empty());
    }

    #[test]
    fn every_root_is_spelled_by_its_own_name() {
        let root = tempfile::tempdir().unwrap();
        for (directory, _) in ROOTS {
            std::fs::create_dir_all(root.path().join(directory)).unwrap();
            std::fs::write(root.path().join(directory).join("held"), "x").unwrap();
        }
        let mark = take(root.path()).unwrap();
        let paths: Vec<&str> = mark.keys().map(String::as_str).collect();
        assert_eq!(
            paths,
            ["[bin]/held", "[brew]/held", "[managed]/held", "~/held"]
        );
    }

    #[test]
    fn new_and_gone_paths_are_a_plus_and_a_minus() {
        let (root, home) = machine();
        let before = take(root.path()).unwrap();
        std::fs::write(home.join(".hushlogin"), "").unwrap();
        std::fs::remove_file(home.join(".zshrc")).unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()).unwrap())),
            "+ ~/.hushlogin\n- ~/.zshrc\n"
        );
    }

    #[test]
    fn changed_bytes_are_a_content_change() {
        let (root, home) = machine();
        let before = take(root.path()).unwrap();
        std::fs::write(home.join(".zshrc"), "export PATH=/usr/bin\n").unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()).unwrap())),
            "~ ~/.zshrc · content\n"
        );
    }

    #[test]
    fn changed_permissions_are_a_mode_change() {
        let (root, home) = machine();
        let before = take(root.path()).unwrap();
        std::fs::set_permissions(home.join(".zshrc"), std::fs::Permissions::from_mode(0o600))
            .unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()).unwrap())),
            "~ ~/.zshrc · mode 644 → 600\n"
        );
    }

    #[test]
    fn a_file_that_became_a_symlink_is_a_kind_change() {
        let (root, home) = machine();
        let before = take(root.path()).unwrap();
        std::fs::remove_file(home.join(".zshrc")).unwrap();
        std::os::unix::fs::symlink("../elsewhere", home.join(".zshrc")).unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()).unwrap())),
            "~ ~/.zshrc · file → symlink\n"
        );
    }

    /// A link is recorded by what it says, never by what it reaches.
    #[test]
    fn a_repointed_symlink_is_a_target_change() {
        let (root, home) = machine();
        let before = take(root.path()).unwrap();
        std::fs::remove_file(home.join(".vimrc")).unwrap();
        std::os::unix::fs::symlink("../other", home.join(".vimrc")).unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()).unwrap())),
            "~ ~/.vimrc · target\n"
        );
    }
}
