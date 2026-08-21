//! What no law reads as a change to the machine.
//!
//! Every entry names the claims matrix rows that allow it. Too wide,
//! and a law can no longer fail; too narrow, and a law is stricter
//! than the rows it comes from, which would fail a niwa that is
//! behaving exactly as designed.

use super::snapshot::Change;

/// The paths every law ignores. A trailing slash carves the directory
/// and everything under it.
const CARVED: [&str; 4] = [
    // Per-machine state, which is niwa's own bookkeeping and never
    // the machine: the journal every apply appends to (C09-03), the
    // `once` markers it keeps (C05-30), the bytes every overwrite
    // archives first (C09-01) and the history that browses them
    // (C09-06), and beside them the lock, the run log, the upstream
    // digest, the machine id, the tags, the drift baseline and the
    // download cache. `~/.config/niwa` is not here: the config repo
    // is the person's, and a law reads it as part of the machine.
    "~/.local/state/niwa/",
    // The two directories on the way to it. niwa makes them when it
    // first writes its state and never takes them back, because they
    // are the XDG places and not niwa's own. They are carved one path
    // each, so `~/.local/share/niwa` stays in plain sight: that one
    // is niwa's, and uninstall removes it (C11-04).
    "~/.local",
    "~/.local/state",
    // The stamp, which every apply rewrites because it carries the
    // second that apply ran in (C10-06). Two applies of one scenario
    // usually land in one second and write the same bytes; the one
    // that straddles a second does not, and that is not a change to
    // the machine. It lives inside the config repo, so it is named on
    // its own rather than covered by the line above.
    "~/.config/niwa/state/",
];

/// The changes a law is left to judge.
pub fn kept(changes: Vec<Change>) -> Vec<Change> {
    changes
        .into_iter()
        .filter(|change| !carved(change.path()))
        .collect()
}

fn carved(path: &str) -> bool {
    CARVED.iter().any(|held| {
        held.strip_suffix('/').map_or_else(
            || path == *held,
            |directory| path == directory || path.starts_with(held),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_journal_and_the_directory_holding_it_are_carved() {
        assert!(carved("~/.local/state/niwa"));
        assert!(carved("~/.local/state/niwa/journal.json"));
        assert!(carved("~/.local/state/niwa/archive/1/etc"));
    }

    #[test]
    fn the_stamp_is_carved_and_the_script_beside_it_is_not() {
        assert!(carved("~/.config/niwa/state/drillhost.toml"));
        assert!(!carved("~/.config/niwa/init.luau"));
    }

    /// A carved directory covers what it holds; a carved path is
    /// itself and nothing else. `~/.local` is one path, so the shared
    /// data directory beside the state directory stays in sight.
    #[test]
    fn a_carved_path_covers_no_directory() {
        assert!(carved("~/.local"));
        assert!(carved("~/.local/state"));
        assert!(!carved("~/.local/share"));
        assert!(!carved("~/.local/share/niwa"));
    }

    /// The config repo is the person's own tree, and what an apply
    /// leaves in the home is the machine itself.
    #[test]
    fn the_home_and_the_config_repo_are_not_carved() {
        assert!(!carved("~/.zshrc"));
        assert!(!carved("~/.config/niwa"));
        assert!(!carved("[bin]/niwa"));
    }
}
