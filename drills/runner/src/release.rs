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
//! The address is the guest's own gateway, which is this computer.
//! `NIWA_RELEASE_BASE` is the installer's documented way in. A
//! scenario names the served release rather than an address, because
//! the port is this run's own.

use std::ffi::{OsStr, OsString};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// The release one run serves, standing on a port of its own.
pub struct Serving {
    /// Where the archive and the checksum stand.
    held: PathBuf,
    /// The version the binary under test reports for itself. A
    /// scenario that names no version installs this one, because the
    /// archive on the port is this one and no other.
    version: String,
    /// The address and port a guest reaches this computer at, once a
    /// guest has named the gateway. A run whose scenarios never
    /// install anything never opens a port at all.
    standing: std::sync::Mutex<Option<Standing>>,
}

/// One listener, on the one interface the guests are on.
struct Standing {
    gateway: String,
    port: u16,
    /// Set when the run ends. The thread that accepts connections
    /// reads it, closes the listener and goes.
    closed: Arc<AtomicBool>,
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
/// one pass over a binary of tens of megabytes, which take seconds, so
/// two minutes is far past either and ends one that has wedged.
const BUILDING: Duration = Duration::from_mins(2);

impl Serving {
    /// Build the release out of the binary under test. Nothing is
    /// served until a guest has said where it reaches this computer.
    pub fn open(under: &Path, niwa: &Path) -> Result<Self, String> {
        let held = self::under(under);
        // The directory is cleared first. A release from the run
        // before this one would otherwise still stand there, and a
        // guest that asked for it by name would install a binary this
        // run never built.
        match std::fs::remove_dir_all(&held) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(unserved(&format!(
                    "{} was not cleared: {error}",
                    held.display()
                )));
            }
        }
        std::fs::create_dir_all(&held)
            .map_err(|error| unserved(&format!("{} was not made: {error}", held.display())))?;
        let version = version(niwa)?;
        let name = format!("niwa-{version}-macos-{}.tar.gz", architecture()?);
        archive(&held, niwa, &name)?;
        checksum(&held, &name)?;
        Ok(Self {
            held,
            version,
            standing: std::sync::Mutex::new(None),
        })
    }

    /// The version the binary under test reports for itself.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The release, as the machine on this guest is told about it.
    ///
    /// The gateway is the guest's own answer, and it is the address
    /// of this computer on the network tart put that guest on. The
    /// listener stands on that address and no other: a port on every
    /// interface would be a port on the person's own network, which
    /// no drill has any business opening.
    pub fn reached(&self, gateway: &str) -> Result<Release, String> {
        let mut standing = self
            .standing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if standing.as_ref().is_none_or(|held| held.gateway != gateway) {
            // A guest on another network is another address, and the
            // one standing is no use to it. The old listener goes.
            if let Some(held) = standing.take() {
                held.closed.store(true, Ordering::Relaxed);
            }
            *standing = Some(self.stand(gateway)?);
        }
        let port = standing.as_ref().map_or(0, |held| held.port);
        // The lock is given back before the release is built: nothing
        // below it reads the listener, and another scenario's guest
        // may be waiting to name its own gateway.
        drop(standing);
        Ok(Release {
            base: format!("http://{gateway}:{port}"),
            version: self.version.clone(),
        })
    }

    /// Take a port on the gateway's own address and answer on it
    /// until the run ends.
    fn stand(&self, gateway: &str) -> Result<Standing, String> {
        // The guest names the address, and only a private one is bound.
        // A guest that answered a public address would put the binary
        // under test on a port reachable from the person's own network,
        // and one that answered `0.0.0.0` would put it on every
        // interface at once.
        let address: IpAddr = gateway.parse().map_err(|_| {
            unserved(&format!(
                "the guest named `{gateway}`, which is no IP address"
            ))
        })?;
        if !servable(address) {
            return Err(unserved(&format!(
                "the guest named {address} to reach this computer at, and only a private address is served"
            )));
        }
        // Nought is the port the operating system picks.
        let listener = TcpListener::bind((address, 0))
            .map_err(|error| unserved(&format!("no port was taken on {address}: {error}")))?;
        let port = listener
            .local_addr()
            .map_err(|error| unserved(&format!("the port taken could not be read: {error}")))?
            .port();
        // The accept loop wakes to look at the flag, so a listener
        // nothing is connecting to still closes when the run ends.
        listener
            .set_nonblocking(true)
            .map_err(|error| unserved(&format!("the listener would not be polled: {error}")))?;
        let closed = Arc::new(AtomicBool::new(false));
        let held = self.held.clone();
        let ending = Arc::clone(&closed);
        let live = Arc::new(AtomicUsize::new(0));
        std::thread::spawn(move || {
            while !ending.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // A neighbour that opened connections without
                        // number would spend one runner thread each. The
                        // guests of one run fetch a handful at a time, so
                        // a connection past the cap is dropped rather
                        // than answered.
                        if live.load(Ordering::Relaxed) >= LIVE {
                            continue;
                        }
                        live.fetch_add(1, Ordering::Relaxed);
                        let held = held.clone();
                        let mine = Arc::clone(&live);
                        // One connection per thread. A fetch that
                        // stalls is one scenario's to fail on, and it
                        // must not hold the guest beside it.
                        std::thread::spawn(move || {
                            // macOS hands an accepted socket the
                            // listener's own non-blocking flag, and a
                            // write to one of those stops part way
                            // through an archive. This connection
                            // blocks, and the timeouts below are what
                            // bound it.
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(PATIENCE));
                            let _ = stream.set_write_timeout(Some(PATIENCE));
                            // One connection answered wrongly is one
                            // fetch that failed, which is the
                            // scenario's to report.
                            let _ = answer(&held, &stream);
                            mine.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(LOOKING);
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Standing {
            gateway: gateway.to_string(),
            port,
            closed,
        })
    }
}

/// The run is over, so the port goes.
///
/// A listener left standing would outlive the drills on a laptop that
/// never quit them, and what it serves is a binary under test.
impl Drop for Serving {
    fn drop(&mut self) {
        let standing = self
            .standing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(held) = standing {
            held.closed.store(true, Ordering::Relaxed);
        }
    }
}

/// How long one connection may take to ask and to be answered.
///
/// A guest fetches an archive of tens of megabytes over a virtual
/// network, which is seconds. Thirty is far past it and ends a
/// connection that has stalled, so no thread waits on a guest that is
/// already gone.
const PATIENCE: Duration = Duration::from_secs(30);

/// How long the accept loop sleeps between looks. A fetch is not a
/// keystroke: a tenth of a second is invisible against a boot, and it
/// keeps a loop that is waiting for nothing off the processor.
const LOOKING: Duration = Duration::from_millis(100);

/// How many bytes of a request line are read before it is cut off. A
/// GET for the longest release name is a few hundred bytes; eight
/// kilobytes is far past it and bounds a client that sends no newline.
const REQUEST_LIMIT: u64 = 8 * 1024;

/// How many connections may be answered at once. Two guests run at a
/// time and each fetches an archive and a checksum, so a handful is the
/// most a run needs; the cap is what a flood of connections meets
/// instead of one runner thread each.
const LIVE: usize = 16;

/// Is this an address a drill may bind and serve on? Only a private,
/// link-local or loopback one: a public address would put the binary
/// under test on the person's own network, and the unspecified address
/// would put it on every interface at once.
const fn servable(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback(),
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
    // The request line is read under a cap. A client that sent an
    // endless line with no newline would otherwise be read into memory
    // without end, and the only line this speaks is a short GET.
    BufReader::new(stream.take(REQUEST_LIMIT)).read_line(&mut asked)?;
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
    let printed = ran(niwa.as_os_str(), &["--version".into()], None)?;
    printed
        .split_whitespace()
        .next_back()
        .map(ToString::to_string)
        .ok_or_else(|| unserved("the binary under test named no version of itself"))
}

/// One tool this computer runs while it builds the release, and what
/// it printed.
///
/// The environment is cleared for the reason every command the drills
/// run clears it: nothing the person's own shell holds may reach a
/// tool the drills spawn, and a tool that read one would be answering
/// about a machine nobody described.
fn ran(program: &OsStr, args: &[OsString], from: Option<&Path>) -> Result<String, String> {
    let mut spawned = std::process::Command::new(program);
    spawned.args(args).env_clear();
    if let Some(from) = from {
        spawned.current_dir(from);
    }
    let named = program.to_string_lossy().into_owned();
    crate::spawn::ran(spawned, None, BUILDING).map_err(|failed| {
        if failed.happened.is_empty() {
            unserved(&format!(
                "{named} exited {} · {}",
                failed.code,
                failed.text.trim()
            ))
        } else {
            unserved(&failed.happened)
        }
    })
}

/// The word `uname -m` answers with, which is the word the installer
/// builds the release name from.
///
/// A macOS guest runs on the architecture this computer has, so the
/// two answer alike, and asking this computer means no guest has to
/// be up before the release is built.
fn architecture() -> Result<String, String> {
    Ok(ran("/usr/bin/uname".as_ref(), &["-m".into()], None)?
        .trim()
        .to_string())
}

/// The release archive: the binary under test, under the one name the
/// installer takes out of it.
fn archive(held: &Path, niwa: &Path, name: &str) -> Result<(), String> {
    ran(
        "/usr/bin/tar".as_ref(),
        &[
            "-czf".into(),
            held.join(name).into(),
            "-C".into(),
            niwa.parent().unwrap_or_else(|| Path::new(".")).into(),
            niwa.file_name().unwrap_or_default().into(),
        ],
        None,
    )
    .map(|_| ())
}

/// The checksum beside it, in the shape `shasum -c` reads back. It
/// names the archive and nothing else, because the installer checks
/// it from the directory it downloaded into.
fn checksum(held: &Path, name: &str) -> Result<(), String> {
    let printed = ran(
        "/usr/bin/shasum".as_ref(),
        &["-a".into(), "256".into(), name.into()],
        Some(held),
    )?;
    std::fs::write(held.join(format!("{name}.sha256")), &printed)
        .map_err(|error| unserved(&format!("the checksum was not written: {error}")))
}

fn unserved(detail: &str) -> String {
    crate::report::refusal(
        "building the release this run serves",
        detail,
        "build the workspace with cargo build, then run the drills again",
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
        let release = serving.reached("127.0.0.1").unwrap();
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
        let base = serving.reached("127.0.0.1").unwrap().base;
        for path in ["/nothing-is-here", "/../../etc/hosts", "/"] {
            let answered = fetch(&format!("{base}{path}"));
            assert!(
                String::from_utf8_lossy(&answered).starts_with("HTTP/1.1 4"),
                "{path} was answered with something"
            );
        }
    }

    /// A guest names the address this computer is reached at, so the
    /// address it names is bound. Only a private one is: a public or
    /// unspecified answer is refused before any port is taken.
    #[test]
    fn only_a_private_address_is_served() {
        let under = tempfile::tempdir().unwrap();
        let niwa = Path::new(crate::REPO).join("target/debug/niwa");
        let serving = Serving::open(under.path(), &niwa).unwrap();
        // Loopback is bound; a private address like a tart gateway
        // passes the same gate but is not an address this test machine
        // holds, so only its acceptance is asserted, through `servable`.
        assert!(serving.reached("127.0.0.1").is_ok());
        assert!(servable("192.168.64.1".parse().unwrap()));
        for public in ["8.8.8.8", "0.0.0.0", "224.0.0.1", "not-an-address"] {
            assert!(serving.reached(public).is_err(), "{public} was served");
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
