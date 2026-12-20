//! What changed between two marks of one machine.
//!
//! A mark is taken after every step, and the machine itself answers
//! for what it holds (`probe.rs`). The laws are diffs between two
//! marks, so this module is the one place that decides what counts as
//! a change at all.

use std::fmt::Write as _;

use crate::probe::{Entry, Held, Mark};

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
    if kind(&was.held) != kind(&now.held) {
        return format!("{} → {}", kind(&was.held), kind(&now.held));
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
            Held::Dir | Held::File { .. } | Held::Other => "content".to_string(),
        });
    }
    told.join(" · ")
}

/// The word a change of kind reads with.
const fn kind(held: &Held) -> &'static str {
    match held {
        Held::Dir => "dir",
        Held::File { .. } => "file",
        Held::Link { .. } => "symlink",
        Held::Other => "socket or pipe",
    }
}

/// The diff as a person reads it, one change per line.
pub fn render(changes: &[Change]) -> String {
    let mut rendered = String::new();
    for change in changes {
        let _ = writeln!(rendered, "{}", change.spoken());
    }
    rendered
}

/// The mark of a tree, as the machine's own probe answers it. Both
/// this module's tests and the law tests above build a tree and mark
/// it this way.
#[cfg(test)]
pub fn take(root: &std::path::Path) -> Mark {
    let roots = [("home", "~"), ("bin", "[bin]")]
        .into_iter()
        .map(|(directory, shown)| crate::probe::Root {
            place: root.join(directory).display().to_string(),
            shown: shown.to_string(),
            depth: None,
            apart: Vec::new(),
        })
        .collect();
    match crate::probe::answer(&crate::probe::Request::Mark { roots }) {
        crate::probe::Response::Mark(mark) => mark.unwrap(),
        _ => panic!("the probe answered a different question"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;
    use std::os::unix::fs::PermissionsExt as _;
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
        let before = take(root.path());
        let after = take(root.path());
        assert!(diff(&before, &after).is_empty());
    }

    /// A rewrite with the bytes that were already there is not a
    /// change any row forbids, so the mark must not see one.
    #[test]
    fn rewriting_the_same_bytes_is_not_a_change() {
        let (root, home) = machine();
        let before = take(root.path());
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::write(home.join(".zshrc"), "export PATH=/bin\n").unwrap();
        assert!(render(&diff(&before, &take(root.path()))).is_empty());
    }

    #[test]
    fn new_and_gone_paths_are_a_plus_and_a_minus() {
        let (root, home) = machine();
        let before = take(root.path());
        std::fs::write(home.join(".hushlogin"), "").unwrap();
        std::fs::remove_file(home.join(".zshrc")).unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()))),
            "+ ~/.hushlogin\n- ~/.zshrc\n"
        );
    }

    #[test]
    fn changed_bytes_are_a_content_change() {
        let (root, home) = machine();
        let before = take(root.path());
        std::fs::write(home.join(".zshrc"), "export PATH=/usr/bin\n").unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()))),
            "~ ~/.zshrc · content\n"
        );
    }

    #[test]
    fn changed_permissions_are_a_mode_change() {
        let (root, home) = machine();
        let before = take(root.path());
        std::fs::set_permissions(home.join(".zshrc"), std::fs::Permissions::from_mode(0o600))
            .unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()))),
            "~ ~/.zshrc · mode 644 → 600\n"
        );
    }

    #[test]
    fn a_file_that_became_a_symlink_is_a_kind_change() {
        let (root, home) = machine();
        let before = take(root.path());
        std::fs::remove_file(home.join(".zshrc")).unwrap();
        std::os::unix::fs::symlink("../elsewhere", home.join(".zshrc")).unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()))),
            "~ ~/.zshrc · file → symlink\n"
        );
    }

    /// A link is recorded by what it says, never by what it reaches.
    #[test]
    fn a_repointed_symlink_is_a_target_change() {
        let (root, home) = machine();
        let before = take(root.path());
        std::fs::remove_file(home.join(".vimrc")).unwrap();
        std::os::unix::fs::symlink("../other", home.join(".vimrc")).unwrap();
        assert_eq!(
            render(&diff(&before, &take(root.path()))),
            "~ ~/.vimrc · target\n"
        );
    }
}
