//! Every question the runner asks a machine's own filesystem, and the
//! one function that answers them.
//!
//! A machine the runner holds in process is asked by calling `answer`
//! here. A machine it reaches over a transport runs the same function
//! as `niwa-drill-shim --probe`, taking the request as JSON on stdin
//! and writing the answer as JSON on stdout. Both binaries hold this
//! file, so one implementation answers for both hosts and no scenario
//! can tell which of them read the machine.
//!
//! Timestamps and inode numbers are deliberately left out of a mark.
//! They move on their own, and rewriting a file with the bytes it
//! already held is not a change any claims row forbids: a law that
//! failed on an mtime would be stricter than C01-01.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// One question about a machine.
#[derive(Serialize, Deserialize)]
pub enum Request {
    /// Everything the machine holds under the roots.
    Mark { root: String },
    /// What stands at one path.
    Stat { path: String },
    /// What one file holds, as text.
    Text { path: String },
    /// The first file under one directory holding the needle.
    Holder { path: String, needle: String },
    /// The ordered call ledger the shims wrote.
    Ledger { control: String },
}

/// One answer, in the shape the question asked for.
///
/// A machine that could not be read answers with the reason inside
/// the variant. That is an answer about the machine, and the runner
/// spells it into the report the assertion would have written.
#[derive(Serialize, Deserialize)]
pub enum Response {
    Mark(Result<Mark, String>),
    Stat(Result<Stat, String>),
    Text(Result<String, String>),
    Holder(Result<Option<String>, String>),
    Ledger(String),
    /// The machine could not be asked at all. It is the transport's
    /// own answer, and never one this function gives.
    Unanswered(String),
}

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
#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The permission bits only. The kind lives in `held`.
    pub mode: u32,
    pub held: Held,
}

/// What stands at a path. A file is remembered by its digest rather
/// than its bytes, so no rendered diff can carry a secret's plaintext
/// (C09-11).
#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub enum Held {
    Dir,
    File { size: u64, sha: String },
    Link { target: String },
}

/// What stands at one path, without following a link: a link standing
/// where a directory was asked for is a different answer.
#[derive(Serialize, Deserialize)]
pub struct Stat {
    pub dir: bool,
    /// The permission bits only, as `ls` and `stat` spell them.
    pub mode: u32,
}

/// Answer one question about the machine this process is running on.
pub fn answer(request: &Request) -> Response {
    match request {
        Request::Mark { root } => Response::Mark(mark(Path::new(root))),
        Request::Stat { path } => Response::Stat(stat(Path::new(path))),
        Request::Text { path } => Response::Text(text(Path::new(path))),
        Request::Holder { path, needle } => {
            Response::Holder(holder(Path::new(path), needle.as_str()))
        }
        Request::Ledger { control } => Response::Ledger(ledger(Path::new(control))),
    }
}

/// Everything the machine holds under the four roots.
fn mark(root: &Path) -> Result<Mark, String> {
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
        let mode = meta.permissions().mode() & MODE;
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

/// The bits a path wears, and whether it is a directory. The link is
/// not followed: what niwa laid down is the question.
fn stat(path: &Path) -> Result<Stat, String> {
    let held = std::fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    Ok(Stat {
        dir: held.is_dir(),
        mode: held.permissions().mode() & MODE,
    })
}

/// The permission bits, without the kind the mode word also carries.
const MODE: u32 = 0o7777;

/// What a file holds. Bytes that are not UTF-8 are read lossily: the
/// needles a scenario asks about are text, and text is what they are
/// held against.
fn text(path: &Path) -> Result<String, String> {
    std::fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|error| error.to_string())
}

/// The first file under this directory holding the needle.
///
/// A directory that is not there holds nothing, which is the honest
/// answer for a machine that archived nothing yet. Bytes that are not
/// UTF-8 are read lossily: the needle is text.
fn holder(place: &Path, needle: &str) -> Result<Option<String>, String> {
    let listed = match std::fs::read_dir(place) {
        Ok(listed) => listed,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{} could not be read: {error}", place.display())),
    };
    for found in listed {
        let path = found
            .map_err(|error| format!("{} could not be read: {error}", place.display()))?
            .path();
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
        if meta.is_dir() {
            if let Some(held) = holder(&path, needle)? {
                return Ok(Some(held));
            }
        } else if meta.is_file() {
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
            if String::from_utf8_lossy(&bytes).contains(needle) {
                return Ok(Some(path.display().to_string()));
            }
        }
    }
    Ok(None)
}

/// What niwa asked the machine for, as the shims wrote it. A ledger
/// no shim has written yet is a machine that was asked for nothing.
fn ledger(control: &Path) -> String {
    std::fs::read_to_string(control.join("calls.log")).unwrap_or_default()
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
    use std::io::Write as _;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    /// A machine holding one of everything the probe can be asked
    /// about: a file, a directory, a dangling symlink, a file with
    /// bits of its own, a tree with the needle buried in it, and a
    /// ledger line.
    fn machine() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        std::fs::create_dir_all(home.join(".config/niwa")).unwrap();
        std::fs::create_dir_all(home.join(".local/state/niwa/archive/2026")).unwrap();
        std::fs::create_dir_all(root.path().join("drill")).unwrap();
        std::fs::write(home.join(".zshrc"), "export PATH=/bin\n").unwrap();
        std::fs::write(home.join(".config/niwa/init.luau"), "return {}\n").unwrap();
        std::fs::write(
            home.join(".local/state/niwa/archive/2026/a1b2c3"),
            "the plaintext\n",
        )
        .unwrap();
        std::fs::set_permissions(
            home.join(".config/niwa/init.luau"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        std::os::unix::fs::symlink("../elsewhere", home.join(".vimrc")).unwrap();
        std::fs::write(
            root.path().join("drill/calls.log"),
            "{\"tool\":\"brew\",\"argv\":[\"outdated\"],\"entry\":\"outdated\",\
             \"step\":1,\"ms\":0,\"truncated\":false,\"hand\":false}\n",
        )
        .unwrap();
        root
    }

    /// Every question, over one machine: the ones with an answer and
    /// the ones whose answer is why the machine could not be read.
    fn questions(root: &Path) -> Vec<Request> {
        let home = root.join("home");
        let spelled = |path: PathBuf| path.display().to_string();
        vec![
            Request::Mark {
                root: spelled(root.to_path_buf()),
            },
            Request::Stat {
                path: spelled(home.join(".zshrc")),
            },
            Request::Stat {
                path: spelled(home.join(".config")),
            },
            Request::Stat {
                path: spelled(home.join(".vimrc")),
            },
            Request::Stat {
                path: spelled(home.join("nothing-is-here")),
            },
            Request::Text {
                path: spelled(home.join(".zshrc")),
            },
            Request::Text {
                path: spelled(home.join("nothing-is-here")),
            },
            Request::Holder {
                path: spelled(home.join(".local/state/niwa/archive")),
                needle: "the plaintext".to_string(),
            },
            Request::Holder {
                path: spelled(home.join(".local/state/niwa/archive")),
                needle: "nothing wrote this".to_string(),
            },
            Request::Holder {
                path: spelled(home.join("no-archive-yet")),
                needle: "the plaintext".to_string(),
            },
            Request::Ledger {
                control: spelled(root.join("drill")),
            },
            Request::Ledger {
                control: spelled(root.join("no-machine-here")),
            },
        ]
    }

    /// The shim, beside the binaries the same `cargo build` made. The
    /// test binary runs from `deps/` under the same target directory,
    /// so this finds the shim wherever the workspace was built.
    fn shim() -> PathBuf {
        let running = std::env::current_exe().unwrap();
        let built = running.parent().unwrap().parent().unwrap();
        let shim = built.join("niwa-drill-shim");
        assert!(
            shim.exists(),
            "{} is not built; run cargo build --workspace",
            shim.display()
        );
        shim
    }

    /// The same question, asked of the same tree through the other
    /// host: one JSON line in, one JSON line out.
    fn through_the_shim(shim: &Path, root: &Path, request: &Request) -> String {
        let mut asked = Command::new(shim)
            .arg("--probe")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .env_clear()
            // An instrumented shim writes its coverage profile where
            // this points, and the default is the directory the test
            // runs in.
            .env("LLVM_PROFILE_FILE", root.join("%p-%m.profraw"))
            .spawn()
            .unwrap();
        let json = serde_json::to_string(request).unwrap();
        asked
            .stdin
            .take()
            .unwrap()
            .write_all(json.as_bytes())
            .unwrap();
        let answered = asked.wait_with_output().unwrap();
        assert!(answered.status.success(), "the shim refused {json}");
        String::from_utf8(answered.stdout).unwrap()
    }

    /// The claim the whole seam rests on: a scenario cannot tell
    /// which host read its machine. One tree, both hosts, the same
    /// bytes for every question the runner knows how to ask.
    #[test]
    fn both_hosts_answer_one_machine_with_the_same_bytes() {
        let machine = machine();
        let shim = shim();
        for request in questions(machine.path()) {
            let here = serde_json::to_string(&answer(&request)).unwrap();
            let there = through_the_shim(&shim, machine.path(), &request);
            assert_eq!(
                here,
                there.trim_end(),
                "the two hosts disagree about {}",
                serde_json::to_string(&request).unwrap()
            );
        }
    }

    #[test]
    fn a_root_the_scenario_never_made_holds_nothing() {
        let root = tempfile::tempdir().unwrap();
        assert!(mark(root.path()).unwrap().is_empty());
    }

    #[test]
    fn every_root_is_spelled_by_its_own_name() {
        let root = tempfile::tempdir().unwrap();
        for (directory, _) in ROOTS {
            std::fs::create_dir_all(root.path().join(directory)).unwrap();
            std::fs::write(root.path().join(directory).join("held"), "x").unwrap();
        }
        let mark = mark(root.path()).unwrap();
        let paths: Vec<&str> = mark.keys().map(String::as_str).collect();
        assert_eq!(
            paths,
            ["[bin]/held", "[brew]/held", "[managed]/held", "~/held"]
        );
    }

    /// A tree the needle is nowhere in is answered no; the file that
    /// holds it is answered by name.
    #[test]
    fn a_tree_answers_with_the_file_that_holds_the_needle() {
        let machine = machine();
        let archive = machine.path().join("home/.local/state/niwa/archive");
        assert_eq!(
            holder(&archive, "the plaintext").unwrap(),
            Some(archive.join("2026/a1b2c3").display().to_string())
        );
        assert_eq!(holder(&archive, "nothing wrote this").unwrap(), None);
    }

    #[test]
    fn a_path_that_is_not_there_is_answered_by_why() {
        let machine = machine();
        let missing = machine.path().join("home/nothing-is-here");
        assert!(stat(&missing).is_err());
        assert!(text(&missing).is_err());
    }
}
