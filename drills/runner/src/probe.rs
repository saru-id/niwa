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
use std::io::Read as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// One question about a machine.
#[derive(Serialize, Deserialize)]
pub enum Request {
    /// Everything the machine holds under the roots it names.
    Mark { roots: Vec<Root> },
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
    /// The file's text, or `None` when nothing stands there. A read that
    /// failed for any other reason is the error, not an empty answer.
    Text(Result<Option<String>, String>),
    Holder(Result<Option<String>, String>),
    /// The ledger, or the empty string when no shim has written one. A
    /// read that failed for any other reason is the error, so a machine
    /// that could not be read is never mistaken for one that stayed
    /// quiet.
    Ledger(Result<String, String>),
    /// The machine could not be asked at all. It is the transport's
    /// own answer, and never one this function gives.
    Unanswered(String),
}

/// One machine, keyed by the path as a report spells it.
pub type Mark = BTreeMap<String, Entry>;

/// One place a mark walks, and how far down it goes.
///
/// `machine.rs` says which places a machine has and how each is
/// spelled; this file only walks them. A depth is what makes a root
/// like `/opt/homebrew` readable at all: the whole of it is a hundred
/// thousand files, and what a law is about is which formulae and casks
/// stand there.
#[derive(Serialize, Deserialize)]
pub struct Root {
    /// The place on the machine.
    pub place: String,
    /// How a report spells it.
    pub shown: String,
    /// How many levels of names below the place a mark records.
    /// Nothing here is the whole tree.
    pub depth: Option<usize>,
    /// The places under this one that a root of their own walks.
    ///
    /// On a real machine the release bin stands inside the home, and
    /// a path both roots reached would be two keys for one change:
    /// the file would be reported once as the home's and once as the
    /// bin's, and a law would read one change as two.
    pub apart: Vec<String>,
}

/// One path, as it stood.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The permission bits only. The kind lives in `held`.
    pub mode: u32,
    pub held: Held,
}

/// What stands at a path. A file is remembered by its digest rather
/// than its bytes, so no rendered diff can carry a secret's plaintext
/// (C09-11).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Held {
    Dir,
    File {
        size: u64,
        sha: String,
    },
    Link {
        target: String,
    },
    /// A socket or a pipe. A real machine's home holds them and a
    /// scenario's own never does.
    Other,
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
        Request::Mark { roots } => Response::Mark(mark(roots)),
        Request::Stat { path } => Response::Stat(stat(Path::new(path))),
        Request::Text { path } => Response::Text(text(Path::new(path))),
        Request::Holder { path, needle } => {
            Response::Holder(holder(Path::new(path), needle.as_str(), 0))
        }
        Request::Ledger { control } => Response::Ledger(ledger(Path::new(control))),
    }
}

/// Everything the machine holds under the roots it was asked about.
fn mark(roots: &[Root]) -> Result<Mark, String> {
    let mut mark = Mark::new();
    for root in roots {
        let place = Path::new(&root.place);
        // A root that names one file is that file, under the name the
        // root was spelled with. `/etc/hosts` is a root of its own
        // because the directory around it is the system's and only the
        // one file is niwa's to change.
        if place.is_file() {
            if let Some(held) = one(place)? {
                mark.insert(root.shown.clone(), held);
            }
            continue;
        }
        walk(place, &root.shown, root.depth, &root.apart, 0, &mut mark)?;
    }
    Ok(mark)
}

/// The deepest a walk or a holder search recurses below a root before
/// it stops and says so. A depth-bounded root stops itself; the `~`
/// root walks with no depth, and a real home reaches nowhere near this
/// far down. A tree deeper than this is a scenario that built one by
/// mistake or an adversary reaching for a stack overflow — either way a
/// red gate naming the path, never a mark taken by letting the stack
/// give out and abort the whole runner with every parallel verdict on
/// it.
const MAX_FRAMES: usize = 64;

/// One directory and what stands under it, down to the depth the root
/// allows. A symlink is recorded by its target and never followed,
/// which is the stance `expect.file` already takes.
fn walk(
    place: &Path,
    shown: &str,
    depth: Option<usize>,
    apart: &[String],
    frames: usize,
    mark: &mut Mark,
) -> Result<(), String> {
    // A depth counts levels of names, so nought is a root nothing
    // under it is recorded from.
    if depth == Some(0) {
        return Ok(());
    }
    // The hard floor a depth-less root would otherwise fall through.
    if frames >= MAX_FRAMES {
        return Err(format!(
            "{} is more than {MAX_FRAMES} levels deep, past what a real home holds; \
             the walk stops here rather than recurse to a stack overflow",
            place.display()
        ));
    }
    let below = depth.map(|held| held - 1);
    let listed = match std::fs::read_dir(place) {
        Ok(listed) => listed,
        // A root a scenario never made is a machine holding nothing
        // there, not a machine that could not be read.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        // A place the account cannot open is one it cannot change
        // either, so it holds nothing this machine is answerable for.
        // macOS answers for a sandboxed container the account may not
        // enter with an interrupted call rather than a refusal, and
        // both mean the same thing here.
        Err(error) if unopenable(&error) => return Ok(()),
        Err(error) => return Err(format!("{} could not be read: {error}", place.display())),
    };
    for found in listed {
        let found =
            found.map_err(|error| format!("{} could not be read: {error}", place.display()))?;
        let path = found.path();
        // A place another root walks is left whole to that root,
        // itself and everything under it. Recording it here as well
        // would key one change twice.
        if apart.iter().any(|held| Path::new(held) == path) {
            continue;
        }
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
        let Some(held) = one(&path)? else {
            continue;
        };
        if matches!(held.held, Held::Dir) {
            walk(&path, &name, below, apart, frames + 1, mark)?;
        }
        mark.insert(name, held);
    }
    Ok(())
}

/// What stands at one path, as a mark records it, or nothing at all
/// when it went away while the mark was being taken.
///
/// A real machine writes and unlinks its own caches the whole time a
/// scenario runs. A file that is gone by the time it is read was never
/// part of the machine the mark is of, and reading one is not a
/// failure.
fn one(path: &Path) -> Result<Option<Entry>, String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{} could not be read: {error}", path.display())),
    };
    let mode = meta.permissions().mode() & MODE;
    let held = if meta.is_symlink() {
        let target = std::fs::read_link(path)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
        let Some(target) = target.to_str() else {
            return Err(format!("{} points outside UTF-8", path.display()));
        };
        Held::Link {
            target: target.to_string(),
        }
    } else if meta.is_dir() {
        Held::Dir
    } else if meta.is_file() {
        // A file the account cannot open still stands there, and what
        // it holds is not this machine's to answer for. Its size and
        // its bits are, and they are what a law then reads.
        let sha = match digested(path, meta.len()) {
            Ok(sha) => sha,
            Err(error) if unopenable(&error) => UNREADABLE.to_string(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{} could not be read: {error}", path.display())),
        };
        Held::File {
            size: meta.len(),
            sha,
        }
    } else {
        // A socket or a pipe, which a real Mac's home holds and a
        // scenario's own never does. It is recorded by standing there
        // and not by what it holds: reading one would never end.
        Held::Other
    };
    Ok(Some(Entry { mode, held }))
}

/// Is this the machine saying the account may not open the path?
///
/// A refusal is the plain answer. An interrupted call is what macOS
/// answers for a sandboxed container the account may not enter, and
/// it means the same thing: the path stands there, and what is
/// inside it is not this machine's to answer for.
fn unopenable(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::Interrupted
    )
}

/// What stands where a digest would, for a file the machine's own
/// account may not open. It is not hexadecimal, so no real digest can
/// ever be mistaken for it.
const UNREADABLE: &str = "unreadable";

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
fn text(path: &Path) -> Result<Option<String>, String> {
    // The link is not followed, and only a regular file is read. A
    // symlink standing where a scenario named a file could point at a
    // path outside the machine, and reading through it would answer for
    // a file this machine does not hold.
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        // A file that is not there is not a read that failed: the caller
        // reads its own meaning into an absent file, and a real read
        // error must never reach it wearing that same answer.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{} could not be read: {error}", path.display())),
    };
    if !meta.is_file() {
        return Err(format!(
            "{} is not a regular file, so its text is not read",
            path.display()
        ));
    }
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{} could not be read: {error}", path.display())),
    }
}

/// The first file under this directory holding the needle.
///
/// A directory that is not there holds nothing, which is the honest
/// answer for a machine that archived nothing yet. Bytes that are not
/// UTF-8 are read lossily: the needle is text.
fn holder(place: &Path, needle: &str, frames: usize) -> Result<Option<String>, String> {
    // The same hard floor the mark walk keeps: an archive tree deeper
    // than a real one is a scenario bug or an attack, and the search
    // says so rather than recurse to a stack overflow.
    if frames >= MAX_FRAMES {
        return Err(format!(
            "{} is more than {MAX_FRAMES} levels deep, past what an archive holds; \
             the search stops here rather than recurse to a stack overflow",
            place.display()
        ));
    }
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
            if let Some(held) = holder(&path, needle, frames + 1)? {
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

/// What niwa asked the machine for, as the shims wrote it. A ledger no
/// shim has written yet is a machine that was asked for nothing; a
/// ledger that could not be read is the error, not that same quiet.
fn ledger(control: &Path) -> Result<String, String> {
    let path = control.join("calls.log");
    match std::fs::read_to_string(&path) {
        Ok(held) => Ok(held),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("{} could not be read: {error}", path.display())),
    }
}

/// How large a file is hashed before it is recorded by its size alone.
/// A real home may hold a file of gigabytes, and reading one whole into
/// memory to hash it for a diff its size already answers is not this
/// probe's to do. 256 MB is far past anything niwa lays down.
const DIGEST_CAP: u64 = 256 * 1024 * 1024;

/// What stands where a digest would for a file past the cap. It is not
/// hexadecimal, so no real digest can be mistaken for it, and it is not
/// `UNREADABLE`, so a large file and an unopenable one read apart.
const OVERSIZE: &str = "oversize";

/// The sha256 of a file, hex, read in chunks so no whole file is held
/// in memory. A file past the cap is recorded by its size alone.
fn digested(path: &Path, size: u64) -> std::io::Result<String> {
    use sha2::Digest as _;
    if size > DIGEST_CAP {
        return Ok(OVERSIZE.to_string());
    }
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = [0u8; 8 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let mut rendered = String::with_capacity(64);
    for byte in hasher.finalize() {
        let _ = write!(rendered, "{byte:02x}");
    }
    Ok(rendered)
}

#[cfg(test)]
pub mod tests {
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
            Request::Mark { roots: four(root) },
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
    pub fn shim() -> PathBuf {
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

    /// The transport seam is transparent. The shim compiles the same
    /// probe code the runner does, so this is not two readers agreeing;
    /// it is one answer surviving a serialize, a fork, a deserialize and
    /// a re-serialize with every byte intact. That is what lets a
    /// scenario read a machine over the shim and get what it would have
    /// read in-process.
    #[test]
    fn a_probe_answer_survives_the_round_trip_through_the_shim() {
        let machine = machine();
        let shim = shim();
        for request in questions(machine.path()) {
            let in_process = serde_json::to_string(&answer(&request)).unwrap();
            let through_shim = through_the_shim(&shim, machine.path(), &request);
            assert_eq!(
                in_process,
                through_shim.trim_end(),
                "the shim's fork answered {} differently from the runner",
                serde_json::to_string(&request).unwrap()
            );
        }
    }

    /// The four places a scenario's machine lives, as `machine.rs`
    /// names them for the stub world.
    fn four(root: &Path) -> Vec<Root> {
        [
            ("home", "~"),
            ("bin", "[bin]"),
            ("brew", "[brew]"),
            ("managed", "[managed]"),
        ]
        .into_iter()
        .map(|(directory, shown)| Root {
            place: root.join(directory).display().to_string(),
            shown: shown.to_string(),
            depth: None,
            apart: Vec::new(),
        })
        .collect()
    }

    /// On a real machine the release bin stands inside the home, and
    /// a root of its own walks it. A file the installer laid there is
    /// one key, spelled the way that root spells it, and never one
    /// change reported twice.
    #[test]
    fn a_place_another_root_walks_is_left_to_that_root() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let bin = home.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("niwa"), "a binary").unwrap();
        std::fs::write(home.join(".zshrc"), "export PATH\n").unwrap();
        let mark = mark(&[
            Root {
                place: home.display().to_string(),
                shown: "~".to_string(),
                depth: None,
                apart: vec![bin.display().to_string()],
            },
            Root {
                place: bin.display().to_string(),
                shown: "[bin]".to_string(),
                depth: None,
                apart: Vec::new(),
            },
        ])
        .unwrap();
        let paths: Vec<&str> = mark.keys().map(String::as_str).collect();
        assert_eq!(paths, ["[bin]/niwa", "~/.local", "~/.zshrc"]);
    }

    #[test]
    fn a_root_the_scenario_never_made_holds_nothing() {
        let root = tempfile::tempdir().unwrap();
        assert!(mark(&four(root.path())).unwrap().is_empty());
    }

    #[test]
    fn every_root_is_spelled_by_its_own_name() {
        let root = tempfile::tempdir().unwrap();
        for directory in ["home", "bin", "brew", "managed"] {
            std::fs::create_dir_all(root.path().join(directory)).unwrap();
            std::fs::write(root.path().join(directory).join("held"), "x").unwrap();
        }
        let mark = mark(&four(root.path())).unwrap();
        let paths: Vec<&str> = mark.keys().map(String::as_str).collect();
        assert_eq!(
            paths,
            ["[bin]/held", "[brew]/held", "[managed]/held", "~/held"]
        );
    }

    /// A depth is what makes a root like the package prefix readable
    /// at all: what a law is about is which formulae stand there, not
    /// the tens of thousands of files inside each one.
    #[test]
    fn a_depth_stops_the_walk_where_the_root_says() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("Cellar/hello/1.0")).unwrap();
        std::fs::write(root.path().join("Cellar/hello/1.0/held"), "x").unwrap();
        let deep = |depth: Option<usize>| -> Vec<String> {
            mark(&[Root {
                place: root.path().display().to_string(),
                shown: "[brew]".to_string(),
                depth,
                apart: Vec::new(),
            }])
            .unwrap()
            .into_keys()
            .collect()
        };
        assert_eq!(deep(Some(1)), ["[brew]/Cellar"]);
        assert_eq!(deep(Some(2)), ["[brew]/Cellar", "[brew]/Cellar/hello"]);
        assert_eq!(
            deep(None),
            [
                "[brew]/Cellar",
                "[brew]/Cellar/hello",
                "[brew]/Cellar/hello/1.0",
                "[brew]/Cellar/hello/1.0/held"
            ]
        );
    }

    /// A depth-less root walking a tree past the frame cap stops with a
    /// Trouble naming the path, not a stack-overflow abort that would
    /// take every parallel verdict with it.
    #[test]
    fn a_tree_past_the_frame_cap_is_a_trouble_not_an_abort() {
        let root = tempfile::tempdir().unwrap();
        // One level past the cap is enough to trip it and cheap to lay
        // down; a real overflow needs thousands.
        let mut here = root.path().to_path_buf();
        for level in 0..=MAX_FRAMES {
            here = here.join(format!("d{level}"));
        }
        std::fs::create_dir_all(&here).unwrap();
        let error = mark(&[Root {
            place: root.path().display().to_string(),
            shown: "~".to_string(),
            depth: None,
            apart: Vec::new(),
        }])
        .err()
        .expect("the walk stops with a Trouble");
        assert!(
            error.contains("levels deep") && error.contains("stack overflow"),
            "{error}"
        );
    }

    /// A root that names one file is that file. `/etc/hosts` is one
    /// because the directory around it is the system's and only the
    /// one file is niwa's to change.
    #[test]
    fn a_root_that_names_one_file_is_that_file() {
        let root = tempfile::tempdir().unwrap();
        let named = root.path().join("hosts");
        std::fs::write(&named, "127.0.0.1 localhost\n").unwrap();
        let mark = mark(&[Root {
            place: named.display().to_string(),
            shown: "/etc/hosts".to_string(),
            depth: None,
            apart: Vec::new(),
        }])
        .unwrap();
        let paths: Vec<&str> = mark.keys().map(String::as_str).collect();
        assert_eq!(paths, ["/etc/hosts"]);
    }

    /// A tree the needle is nowhere in is answered no; the file that
    /// holds it is answered by name.
    #[test]
    fn a_tree_answers_with_the_file_that_holds_the_needle() {
        let machine = machine();
        let archive = machine.path().join("home/.local/state/niwa/archive");
        assert_eq!(
            holder(&archive, "the plaintext", 0).unwrap(),
            Some(archive.join("2026/a1b2c3").display().to_string())
        );
        assert_eq!(holder(&archive, "nothing wrote this", 0).unwrap(), None);
    }

    #[test]
    fn a_path_that_is_not_there_is_answered_by_why() {
        let machine = machine();
        let missing = machine.path().join("home/nothing-is-here");
        // stat says why it could not read the path: it is not there.
        let why = stat(&missing).err().unwrap();
        assert!(why.contains("No such file"), "{why}");
        // A file that is not there is not a read that failed: text
        // tells the two apart so a caller reading its own meaning into
        // an absent file never reads it into an unreadable one.
        assert_eq!(text(&missing), Ok(None));
    }
}
