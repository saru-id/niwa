//! The release a real-world run serves, and where a guest fetches it.
//!
//! Day one is a download. The installer fetches an archive and the
//! checksum beside it, refuses everything after a mismatch, and lays
//! what the archive held. A scenario about day one has to have
//! something real to fetch, so the run builds a release out of the
//! binary under test and serves it over HTTP from this computer. What
//! a guest then installs is this checkout's own niwa, arriving the
//! way a person's would.
//!
//! The address is the guest's own gateway, which is this computer:
//! `NIWA_RELEASE_BASE` is the installer's documented way in, and a
//! scenario names the served release rather than an address, because
//! the port is this run's own.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The release one run serves, standing on a port of its own.
pub struct Serving {
    port: u16,
    /// The version the binary under test reports for itself. A
    /// scenario that names no version installs this one, because the
    /// archive on the port is this one and no other.
    version: String,
}

/// The release as one scenario's machine is told about it.
#[derive(Clone)]
pub struct Release {
    /// `NIWA_RELEASE_BASE`, holding the address this guest reaches
    /// the serving computer at.
    pub base: String,
    pub version: String,
}

/// How long the archive and the checksum may take to build. Both are
/// one pass over a binary of tens of megabytes.
const BUILDING: Duration = Duration::from_mins(2);

impl Serving {
    /// Build the release out of the binary under test and start
    /// serving it. The thread outlives this call and dies with the
    /// run.
    pub fn open(under: &Path, niwa: &Path) -> Result<Self, String> {
        let held = self::under(under);
        std::fs::create_dir_all(&held)
            .map_err(|error| unserved(&format!("{} was not made: {error}", held.display())))?;
        let version = version(niwa)?;
        let name = format!("niwa-{version}-macos-{}.tar.gz", architecture()?);
        archive(&held, niwa, &name)?;
        checksum(&held, &name)?;
        // Nought is the port the operating system picks, and the
        // address is every interface: the guest reaches this computer
        // on the network tart put it on, which is not the loopback.
        let listener = TcpListener::bind(("0.0.0.0", 0))
            .map_err(|error| unserved(&format!("no port was taken: {error}")))?;
        let port = listener
            .local_addr()
            .map_err(|error| unserved(&format!("the port taken could not be read: {error}")))?
            .port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // One connection answered wrongly is one fetch that
                // failed, which is the scenario's to report. The
                // server goes on standing.
                let _ = answer(&held, &stream);
            }
        });
        Ok(Self { port, version })
    }

    /// The release, as the machine on this guest is told about it.
    pub fn reached(&self, gateway: &str) -> Release {
        Release {
            base: format!("http://{gateway}:{}", self.port),
            version: self.version.clone(),
        }
    }
}

/// One request, answered from the directory the release stands in.
///
/// It speaks the little of HTTP that `curl -fsSL` needs: a request
/// line, a status, a length and the bytes. A path naming anything but
/// a file in that directory is a refusal, so no request can reach out
/// of it.
fn answer(held: &Path, stream: &TcpStream) -> std::io::Result<()> {
    let mut asked = String::new();
    BufReader::new(stream).read_line(&mut asked)?;
    let mut spoken = stream;
    let Some(name) = asked
        .split_whitespace()
        .nth(1)
        .map(|path| path.trim_matches('/'))
    else {
        return spoken.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");
    };
    if name.is_empty() || name.contains('/') {
        return spoken.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
    }
    let Ok(bytes) = std::fs::read(held.join(name)) else {
        return spoken.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
    };
    spoken.write_all(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\n\
             Connection: close\r\n\r\n",
            bytes.len()
        )
        .as_bytes(),
    )?;
    spoken.write_all(&bytes)
}

/// The version the binary under test reports for itself.
///
/// It is asked of the binary rather than read off a manifest, because
/// what the archive holds is the binary, and the version a person
/// sees afterwards is the one it prints.
fn version(niwa: &Path) -> Result<String, String> {
    let mut spawned = std::process::Command::new(niwa);
    spawned.arg("--version").env_clear();
    let transcript = crate::spawn::piped(spawned, None, BUILDING)
        .map_err(|trouble| unserved(&trouble.happened))?;
    transcript
        .text
        .split_whitespace()
        .next_back()
        .map(ToString::to_string)
        .ok_or_else(|| unserved("the binary under test named no version of itself"))
}

/// The word `uname -m` answers with, which is the word the installer
/// builds the release name from.
///
/// A macOS guest runs on the architecture this computer has, so the
/// two answer alike, and asking this computer means no guest has to
/// be up before the release is built.
fn architecture() -> Result<String, String> {
    let mut spawned = std::process::Command::new("/usr/bin/uname");
    spawned.arg("-m").env_clear();
    let transcript = crate::spawn::piped(spawned, None, BUILDING)
        .map_err(|trouble| unserved(&trouble.happened))?;
    Ok(transcript.text.trim().to_string())
}

/// The release archive: the binary under test, under the one name the
/// installer takes out of it.
fn archive(held: &Path, niwa: &Path, name: &str) -> Result<(), String> {
    let mut spawned = std::process::Command::new("/usr/bin/tar");
    spawned
        .arg("-czf")
        .arg(held.join(name))
        .arg("-C")
        .arg(niwa.parent().unwrap_or_else(|| Path::new(".")))
        .arg(niwa.file_name().unwrap_or_default())
        .env_clear();
    let transcript = crate::spawn::piped(spawned, None, BUILDING)
        .map_err(|trouble| unserved(&trouble.happened))?;
    if transcript.code == 0 {
        return Ok(());
    }
    Err(unserved(&format!(
        "tar exited {} \u{b7} {}",
        transcript.code,
        transcript.text.trim()
    )))
}

/// The checksum beside it, in the shape `shasum -c` reads back. It
/// names the archive and nothing else, because the installer checks
/// it from the directory it downloaded into.
fn checksum(held: &Path, name: &str) -> Result<(), String> {
    let mut spawned = std::process::Command::new("/usr/bin/shasum");
    spawned.arg("-a").arg("256").arg(name).current_dir(held);
    let transcript = crate::spawn::piped(spawned, None, BUILDING)
        .map_err(|trouble| unserved(&trouble.happened))?;
    if transcript.code != 0 {
        return Err(unserved(&format!(
            "shasum exited {} \u{b7} {}",
            transcript.code,
            transcript.text.trim()
        )));
    }
    std::fs::write(held.join(format!("{name}.sha256")), &transcript.text)
        .map_err(|error| unserved(&format!("the checksum was not written: {error}")))
}

fn unserved(detail: &str) -> String {
    format!(
        "\u{2717} building the release this run serves\n  \
         {detail}\n  \
         build the workspace with cargo build, then run the drills again\n  \
         nothing was touched"
    )
}

/// Where the release stands, from the tier's own directory.
pub fn under(under: &Path) -> PathBuf {
    under.join("release")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;
    use std::io::Read as _;

    /// The release a run serves is the binary under test, in the
    /// archive the installer unpacks, with the checksum it verifies
    /// before anything is laid down.
    #[test]
    fn the_release_is_the_binary_under_test_and_the_checksum_beside_it() {
        let under = tempfile::tempdir().unwrap();
        let niwa = Path::new(crate::REPO).join("target/debug/niwa");
        let serving = Serving::open(under.path(), &niwa).unwrap();
        let name = format!(
            "niwa-{}-macos-{}.tar.gz",
            serving.version,
            architecture().unwrap()
        );
        let held = super::under(under.path());
        assert!(held.join(&name).is_file());
        let sum = std::fs::read_to_string(held.join(format!("{name}.sha256"))).unwrap();
        assert!(sum.trim_end().ends_with(&name), "{sum}");

        // What the installer does with them: fetch, check, unpack.
        let work = tempfile::tempdir().unwrap();
        let release = serving.reached("127.0.0.1");
        for wanted in [name.clone(), format!("{name}.sha256")] {
            let fetched = fetch(&format!("{}/{wanted}", release.base));
            std::fs::write(work.path().join(&wanted), fetched).unwrap();
        }
        let checked = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("shasum -a 256 -c '{name}.sha256' --status"))
            .current_dir(work.path())
            .status()
            .unwrap();
        assert!(checked.success(), "the served checksum does not match");
        let opened = std::process::Command::new("/usr/bin/tar")
            .arg("-xzf")
            .arg(work.path().join(&name))
            .arg("-C")
            .arg(work.path())
            .arg("niwa")
            .status()
            .unwrap();
        assert!(opened.success());
        assert!(work.path().join("niwa").is_file());
    }

    /// A request for anything but a file the release directory holds
    /// is answered no. Nothing a guest asks for can reach out of it.
    #[test]
    fn a_request_that_names_no_release_file_is_refused() {
        let under = tempfile::tempdir().unwrap();
        let niwa = Path::new(crate::REPO).join("target/debug/niwa");
        let serving = Serving::open(under.path(), &niwa).unwrap();
        let base = serving.reached("127.0.0.1").base;
        for path in ["/nothing-is-here", "/../../etc/hosts", "/"] {
            let answered = fetch(&format!("{base}{path}"));
            assert!(
                String::from_utf8_lossy(&answered).starts_with("HTTP/1.1 4"),
                "{path} was answered with something"
            );
        }
    }

    /// One GET, and the body it answered with.
    fn fetch(url: &str) -> Vec<u8> {
        let (address, path) = url.trim_start_matches("http://").split_once('/').unwrap();
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        stream
            .write_all(format!("GET /{path} HTTP/1.1\r\nHost: {address}\r\n\r\n").as_bytes())
            .unwrap();
        let mut answered = Vec::new();
        stream.read_to_end(&mut answered).unwrap();
        let Some(at) = answered
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .filter(|_| answered.starts_with(b"HTTP/1.1 200"))
        else {
            return answered;
        };
        answered.split_off(at + 4)
    }
}
