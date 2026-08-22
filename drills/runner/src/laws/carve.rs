//! What no law reads as a change to the machine.
//!
//! Every entry names the claims matrix rows that allow it. Too wide,
//! and a law can no longer fail; too narrow, and a law is stricter
//! than the rows it comes from, which would fail a niwa that is
//! behaving as designed.
//!
//! The CARVED list holds for every law. Two carve-outs do not: the
//! stamp holds only for a diff that spans an apply, because an apply
//! is the one verb that writes it, and the downloaded mise versions
//! hold only for L2's diff across an undo, because the undo is the one
//! verb their asymmetry is about.

use super::snapshot::Change;

/// The paths every law ignores. A trailing slash carves the directory
/// and everything under it.
const CARVED: [&str; 5] = [
    // Per-machine state, which is niwa's own bookkeeping and never
    // the machine: the journal every apply appends to (C09-03), the
    // `once` markers it keeps (C05-30), the bytes every overwrite
    // archives first (C09-01) and the history that browses them
    // (C09-06), and beside them the lock, the run log, the upstream
    // digest, the machine id, the tags, the drift baseline and the
    // download cache. `~/.config/niwa` is not here: the config repo
    // is the person's, and a law reads it as part of the machine.
    "~/.local/state/niwa/",
    // The three directories niwa makes on the way to somewhere else
    // and never takes back. Two are on the way to its state and one
    // is where a release binary lands, and all three are the XDG
    // places rather than niwa's own. They are carved one path each,
    // so `~/.local/share/niwa` stays in plain sight: that one is
    // niwa's, and uninstall removes it (C11-04). What lands inside
    // them stays in sight too, so a binary an undo left behind is
    // still a law's to read.
    "~/.local",
    "~/.local/state",
    "~/.local/bin",
    // The harness's own, and no part of any machine: a notification
    // goes on a screen, and the drill world has none, so
    // drills/contracts/osascript.luau writes the script here instead.
    // niwa never reads it and no law is about it.
    "~/.notifications",
];

/// The stamp, which every apply rewrites because it carries the
/// second that apply ran in (C10-06). Two applies of one scenario
/// usually land in one second and write the same bytes; the one that
/// straddles a second does not, and that is not a change to the
/// machine.
///
/// It lives inside the config repo, which no other carve-out covers,
/// and only a diff spanning an apply may ignore it: the injected plan
/// and the injected doctor write no stamp, and what uninstall left of
/// the config repo is the machine's own (C13-02).
const STAMP: &str = "~/.config/niwa/state/";

/// The versions mise downloaded, which undo leaves on disk.
///
/// C09-04 says a package the run installed is uninstalled. niwa
/// reverses a mise tool with `unuse`, which takes the tool out of the
/// global config and keeps the downloaded versions, and `src/mise.rs`
/// names that asymmetry and accepts it: presence is by filesystem, and
/// downloads are never deleted. So an undo that left this directory
/// did what niwa asked mise to do.
///
/// Only L2 ignores it, because the undo is the only verb the
/// asymmetry is about. L1 and L4 read it, so an apply that installs
/// nothing new and a plan that promises nothing are still held to
/// leaving it alone; L6 reads it, so a version a scenario put there
/// survives an uninstall (C13-02).
const DOWNLOADED: &str = "~/.local/share/mise/installs/";

/// The changes a law is left to judge.
pub fn kept(changes: Vec<Change>) -> Vec<Change> {
    changes
        .into_iter()
        .filter(|change| !CARVED.iter().any(|held| carves(held, change.path())))
        .collect()
}

/// The same, for a diff running from before an apply to after one.
pub fn across_an_apply(changes: Vec<Change>) -> Vec<Change> {
    kept(changes)
        .into_iter()
        .filter(|change| !carves(STAMP, change.path()))
        .collect()
}

/// The same again, for the diff L2 reads from before an apply to
/// after the undo that reversed it.
pub fn across_an_undo(changes: Vec<Change>) -> Vec<Change> {
    across_an_apply(changes)
        .into_iter()
        .filter(|change| !carves(DOWNLOADED, change.path()))
        .collect()
}

/// Does one carved path cover this one?
///
/// The matching is `churn::covered`, which is the other list's. The
/// two lists are kept apart on purpose and share nothing but this:
/// what a trailing slash means is one question, and two answers to it
/// could drift.
fn carves(held: &str, path: &str) -> bool {
    crate::churn::covered(held, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Does a law reading this diff see the path at all?
    fn carved(path: &str) -> bool {
        kept(vec![Change::Added(path.to_string())]).is_empty()
    }

    /// The same, for the laws whose diff spans an apply.
    fn carved_across_an_apply(path: &str) -> bool {
        across_an_apply(vec![Change::Added(path.to_string())]).is_empty()
    }

    /// And for L2, whose diff spans an apply and the undo of it.
    fn carved_across_an_undo(path: &str) -> bool {
        across_an_undo(vec![Change::Added(path.to_string())]).is_empty()
    }

    /// `unuse` keeps the downloads, so only the undo may ignore them.
    /// L1, L4 and L6 read that directory like any other in the home.
    #[test]
    fn a_mise_download_is_carved_across_an_undo_and_nowhere_else() {
        let held = "~/.local/share/mise/installs/node/1.0.0";
        assert!(carved_across_an_undo(held));
        assert!(!carved_across_an_apply(held));
        assert!(!carved(held));
        assert!(!carved_across_an_undo("~/.local/share/mise/plugins/node"));
    }

    #[test]
    fn the_journal_and_the_directory_holding_it_are_carved() {
        assert!(carved("~/.local/state/niwa"));
        assert!(carved("~/.local/state/niwa/journal.json"));
        assert!(carved("~/.local/state/niwa/archive/1/etc"));
    }

    /// The stamp moves because an apply wrote it, so only a diff that
    /// spans an apply may ignore it.
    #[test]
    fn the_stamp_is_carved_across_an_apply_and_nowhere_else() {
        assert!(carved_across_an_apply(
            "~/.config/niwa/state/drillhost.toml"
        ));
        assert!(!carved("~/.config/niwa/state/drillhost.toml"));
        assert!(!carved_across_an_apply("~/.config/niwa/init.luau"));
    }

    /// A carved directory covers what it holds; a carved path is
    /// itself and nothing else. `~/.local` is one path, so the shared
    /// data directory beside the state directory stays in sight.
    #[test]
    fn a_carved_path_covers_no_directory() {
        assert!(carved("~/.local"));
        assert!(carved("~/.local/state"));
        assert!(carved("~/.local/bin"));
        assert!(!carved("~/.local/share"));
        assert!(!carved("~/.local/share/niwa"));
        assert!(!carved("~/.local/bin/fd"));
    }

    /// The notification log is the harness's own: on a real Mac the
    /// notification goes on a screen and leaves no file at all.
    #[test]
    fn the_notification_log_is_carved() {
        assert!(carved("~/.notifications"));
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
