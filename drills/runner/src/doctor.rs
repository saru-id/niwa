//! `drills doctor`: what this computer has to be before a real-world
//! run means anything.
//!
//! A real-world scenario costs minutes and a guest. A run that starts
//! on a computer with the wrong tart, no image, no room on the disk or
//! yesterday's clones still standing fails somewhere in the middle and
//! reports it as niwa's fault. Every check here is one of those, asked
//! before anything boots.
//!
//! One check is the stub world's: the git every stub machine forwards
//! its git calls to. It runs on this computer whatever world a run
//! asks for, so a doctor is where a missing one is found first.
//!
//! Two of the checks need a guest, and the guest is what makes them:
//! the Local Network permission has no interface to read, and what a
//! derived image is is written inside it. A doctor that quietly
//! checked four things and printed a clean bill would be claiming
//! more than it read.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::images::{FILE, Images, STAMP};
use crate::report::refusal;
use crate::vm;
use crate::vm::drive::Unbooted;

/// What one check found.
enum Found {
    /// It holds, and this is the one line that says so.
    Well(String),
    /// It does not, in the four questions.
    Ill(String),
}

/// What the person asked `drills doctor` for.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each one is a flag the command line carries, and one shape of the verb reads it"
)]
pub struct Asked {
    /// Print one derived image's stamp, and make no other check.
    pub stamp: Option<String>,
    /// Boot the witness again rather than reading the cached one.
    pub fresh: bool,
    /// Delete every clone an earlier run left standing.
    pub reap: bool,
    /// Harvest what one base state's image moves on its own.
    pub churn: Option<String>,
    /// Harvest against no frozen list at all, so the window is read
    /// from nothing rather than added to.
    pub unseeded: bool,
    /// Fill the window with the catalog rather than leaving the
    /// machine alone.
    pub busy: bool,
}

/// `drills doctor`, in the one of its four shapes that was asked for.
pub fn verb(repo: &Path, asked: &Asked) -> ExitCode {
    if let Some(state) = &asked.stamp {
        return stamp(repo, state);
    }
    if let Some(state) = &asked.churn {
        return crate::churn::window::read(repo, state, asked.unseeded, asked.busy);
    }
    if asked.reap {
        return match machines() {
            Ok(machines) => vm::reap(repo, &machines),
            Err(refusal) => {
                eprintln!("{refusal}");
                ExitCode::FAILURE
            }
        };
    }
    run(repo, asked.fresh)
}

/// Read this computer, and say whether a real-world run could mean
/// anything on it.
pub fn run(repo: &Path, fresh: bool) -> ExitCode {
    let mut found = Vec::new();
    let images = match Images::load(repo) {
        Ok(images) => images,
        Err(refusal) => {
            eprintln!("{}", unread(&refusal));
            return ExitCode::FAILURE;
        }
    };
    // The version comes first, and the list is read once for the two
    // checks that read it: a tart that is not the pinned one is a
    // reason to doubt everything under it.
    found.push(version());
    match machines() {
        Ok(machines) => {
            found.extend(present(&images, repo, &machines));
            found.push(standing(&machines));
        }
        Err(refusal) => found.push(Found::Ill(refusal)),
    }
    found.push(room());
    found.push(git());
    // The boots answer the last two: the gate is what a clone that
    // took an address and then refused port 22 at once is, and every
    // property of a running guest is read on a guest that proved
    // there is no gate. Each image is read on one of its own, because
    // what a derived image is can only be read inside it.
    let (gate, witnesses) = booted(repo, &images, fresh);
    found.push(gate);
    found.extend(witnesses);

    let mut ill = 0usize;
    for held in &found {
        match held {
            Found::Well(line) => println!("{line}"),
            Found::Ill(report) => {
                ill += 1;
                println!("{report}");
            }
        }
    }
    println!(
        "{} check{} · {ill} failed",
        found.len(),
        if found.len() == 1 { "" } else { "s" }
    );
    if ill == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The stamp a derived image's recipe has to leave inside the guest.
///
/// The recipe runs in the guest and cannot compute it: half of it is
/// the digest of the base image, which only the host knows. So the
/// host prints it and the person building the image hands it over.
pub fn stamp(repo: &Path, state: &str) -> ExitCode {
    match Images::load(repo).and_then(|images| images.stamp(repo, state)) {
        Ok(stamp) => {
            print!("{stamp}");
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!("{}", unread(&refusal));
            ExitCode::FAILURE
        }
    }
}

/// Check 1: the tool the whole tier is built on, at the version its
/// argv was written against.
fn version() -> Found {
    let doing = "checking the version of tart";
    let Ok(transcript) = crate::spawn::piped(vm::tart(&vm::version()), None, crate::spawn::ASKING)
    else {
        return Found::Ill(refusal(
            doing,
            "tart did not run; nothing on the PATH answers to that name",
            "install it with brew install cirruslabs/cli/tart",
        ));
    };
    let spoken = vm::spoken(&transcript.text);
    if transcript.code != 0 {
        return Found::Ill(refusal(
            doing,
            &format!("tart exited {} · {spoken}", transcript.code),
            "run tart --version by hand and fix what it says",
        ));
    }
    if spoken != vm::PIN {
        return Found::Ill(refusal(
            doing,
            &format!(
                "tart is {spoken}, and the drills are written against {}",
                vm::PIN
            ),
            "install the pinned version, or move the pin in drills/runner/src/vm.rs and read the argv it builds",
        ));
    }
    Found::Well(format!(
        "✓ tart · {spoken} · the version the drills are written against"
    ))
}

/// Check 2: every base state a scenario may name has its image here.
///
/// A derived image is present or absent like any other, and that is
/// all this computer can say about it: what makes it the right one is
/// a stamp inside the guest, and reading that needs a boot.
fn present(images: &Images, repo: &Path, machines: &[vm::Listed]) -> Vec<Found> {
    let mut found = Vec::new();
    for image in images.all() {
        let name = image.name();
        let doing = format!("checking that the {} image is on this machine", image.state);
        if !vm::holds(machines, &name) {
            let next = image.recipe.as_ref().map_or_else(
                || format!("pull it with tart pull {name}"),
                |recipe| format!("build it once, the way {recipe} says at the top of the file"),
            );
            found.push(Found::Ill(refusal(
                &doing,
                &format!("no image on this machine is called {name}"),
                &next,
            )));
            continue;
        }
        // The churn list is harvested from a boot, so an image can be
        // here with none frozen yet. That image cannot be run on: with
        // no list, every path macOS moves reads as niwa's work. So an
        // image is only well when its list is there and reads back
        // against this pin.
        if let Err(refused) = crate::churn::load(repo, images, image) {
            found.push(Found::Ill(refusal(
                &doing,
                &refused,
                &format!(
                    "harvest the list with {} doctor --churn {}, then freeze what is the \
                     operating system's",
                    crate::report::DRILLS,
                    image.state
                ),
            )));
            continue;
        }
        // The digest is the whole pin for an image from a registry, so
        // its name being here is the check. A derived image has no
        // digest, and the stamp that stands in for one is inside it,
        // where the witness boot reads it.
        let pinned = image.recipe.as_ref().map_or_else(
            || "pinned by its digest".to_string(),
            |recipe| format!("built by {recipe}, and the witness reads its stamp"),
        );
        found.push(Found::Well(format!(
            "✓ image · {} · {name} is here · {pinned} · reached as {} · churn {} is frozen",
            image.state, image.user, image.churn
        )));
    }
    found
}

/// Check 3: room for the guests.
fn room() -> Found {
    let doing = "checking the disk against the real-world budget";
    let store = store();
    let Ok(transcript) = crate::spawn::piped(df(&store), None, crate::spawn::ASKING) else {
        return Found::Ill(refusal(
            doing,
            "df did not run",
            "run df -k on the tart store by hand and fix what it says",
        ));
    };
    let spare = match spare(&transcript.text) {
        Ok(spare) => spare,
        Err(happened) => {
            return Found::Ill(refusal(
                doing,
                &happened,
                "run df -k on the tart store by hand and read what it says",
            ));
        }
    };
    if spare < vm::BUDGET_GB {
        return Found::Ill(refusal(
            doing,
            &format!(
                "{} holds {spare} GB, and the real-world tier is budgeted {} GB",
                store.display(),
                vm::BUDGET_GB
            ),
            "make room, or take an image this tier no longer runs on off the machine with tart delete",
        ));
    }
    Found::Well(format!(
        "✓ disk · {spare} GB free under {} · the tier is budgeted {} GB",
        store.display(),
        vm::BUDGET_GB
    ))
}

/// Check 3b: the git a stub machine forwards to.
///
/// `drills/contracts/git.luau` hands every git call to `/usr/bin/git`.
/// Without the developer tools that path opens an installer dialog
/// rather than answering, and a scenario waits on it until its
/// deadline. So this asks where the tools are, which opens nothing,
/// and never runs git itself.
fn git() -> Found {
    let doing = "checking the developer tools the stub world's git needs";
    let next = "install them with xcode-select --install, then run the doctor again";
    let mut asked = std::process::Command::new("/usr/bin/xcode-select");
    asked.arg("-p");
    let Ok(transcript) = crate::spawn::piped(asked, None, crate::spawn::ASKING) else {
        return Found::Ill(refusal(doing, "xcode-select did not run", next));
    };
    let spoken = vm::spoken(&transcript.text);
    if transcript.code != 0 {
        return Found::Ill(refusal(
            doing,
            &format!("xcode-select -p exited {} · {spoken}", transcript.code),
            next,
        ));
    }
    Found::Well(format!(
        "✓ git · the developer tools are at {spoken} · a stub machine forwards git to /usr/bin/git"
    ))
}

/// Check 4: clones from an earlier run.
///
/// One left running holds a place among the two guests macOS allows,
/// and every one of them holds disk. A run that met either would fail
/// in the middle and blame the scenario it was on.
fn standing(machines: &[vm::Listed]) -> Found {
    let left = vm::leftovers(machines);
    if left.is_empty() {
        return Found::Well("✓ machines · no drill clone is left standing".to_string());
    }
    let named: Vec<String> = left
        .iter()
        .map(|held| {
            format!(
                "{} ({} GB, {})",
                held.name,
                held.size,
                if held.running { "running" } else { "stopped" }
            )
        })
        .collect();
    Found::Ill(refusal(
        "checking for clones an earlier run left behind",
        &format!(
            "{} of them {} still here: {}",
            left.len(),
            if left.len() == 1 { "is" } else { "are" },
            named.join(", ")
        ),
        "read the one you meant to keep, then take each away with tart delete <name>",
    ))
}

/// Checks 5 and 6, which are the boots.
///
/// The gate has no interface to read, so the reading is operational:
/// a clone that takes a DHCP lease and then refuses port 22 at once
/// is the Local Network permission, and a clone that takes a lease
/// and never answers is still booting. Every other property the
/// catalog stands on is a property of a running guest, so a guest
/// that proved there is no gate is where they are read.
///
/// Every image is read on a guest of its own. A derived image's whole
/// pin is the stamp inside it, and the build a guest reports is a
/// number only that guest can say.
fn booted(repo: &Path, images: &Images, fresh: bool) -> (Found, Vec<Found>) {
    let mut witnesses = Vec::new();
    // Nothing has been reached yet, so the grant has not been tested
    // either. The first boot decides it for the whole run.
    let mut gate = None;
    for image in images.all() {
        let doing = format!("reading the {} image on a guest of its own", image.state);
        if matches!(gate, Some(Found::Ill(_))) {
            witnesses.push(Found::Ill(refusal(
                &doing,
                "an earlier guest could not be reached, so this one was never booted",
                &format!(
                    "fix what the check above says, then run {} doctor again",
                    crate::report::DRILLS
                ),
            )));
            continue;
        }
        match reading(repo, image, fresh) {
            Ok(witness) => {
                gate.get_or_insert_with(Witness::gate);
                witnesses.push(witness.told(repo, images, image));
            }
            Err(Unbooted::Gate(happened)) => {
                gate = Some(Found::Ill(refusal(
                    "checking the Local Network permission",
                    &happened,
                    &granting(),
                )));
                witnesses.push(Found::Ill(refusal(
                    &doing,
                    "the guest could not be reached, so nothing on it was read",
                    &format!(
                        "grant the Local Network permission, then run {} doctor again",
                        crate::report::DRILLS
                    ),
                )));
            }
            Err(Unbooted::Cold(happened)) => {
                gate.get_or_insert_with(|| {
                    Found::Ill(refusal(
                        "checking the Local Network permission",
                        &format!(
                            "the witness guest never came up, so the grant was never tested: \
                             {happened}"
                        ),
                        &format!(
                            "run {} doctor --fresh again once the guest boots",
                            crate::report::DRILLS
                        ),
                    ))
                });
                witnesses.push(Found::Ill(refusal(
                    &doing,
                    &happened,
                    &format!("run {} doctor --fresh again", crate::report::DRILLS),
                )));
            }
        }
    }
    (gate.unwrap_or_else(Witness::gate), witnesses)
}

/// One image's witness: the reading that is cached against it, or a
/// fresh boot.
///
/// The cache is keyed by the image and the tart that booted it,
/// because those two are the whole of what it is a reading of. A
/// second boot of the same pair would say the same thing and cost
/// three and a half minutes.
fn reading(repo: &Path, image: &crate::images::Image, fresh: bool) -> Result<Witness, Unbooted> {
    if !fresh
        && let Some(held) = Witness::cached(repo, &image.state)
        && held.image == image.name()
        && held.tart == vm::PIN
    {
        return Ok(held);
    }
    let witness = Witness::read(repo, image)?;
    let _ = witness.cache(repo, &image.state);
    Ok(witness)
}

/// What one boot of one pinned image proved.
///
/// Every property the catalog stands on is a yes or a no the guest
/// answered, and the record is what a person reads out of
/// `witness-<state>.json`, so each one keeps its own name.
#[derive(serde::Serialize, serde::Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each one is a question the guest answered for itself"
)]
struct Witness {
    /// The image, digest and all.
    image: String,
    tart: String,
    /// The build the guest reported for itself.
    build: String,
    product: String,
    /// Whether the account the runner reaches the guest as can raise
    /// its rights without a password. The runner's own setup needs
    /// this; niwa never asks for it.
    sudo: bool,
    /// Whether the guest holds a live login session. Everything the
    /// catalog says about launchd agents stands on this.
    session: bool,
    /// Whether the payload share arrived where the runner mounts it.
    payload: bool,
    /// Whether the guest's account holds a key of anybody else's.
    ///
    /// An image is built over a connection, and a connection leaves a
    /// key behind. A key baked into an image is a credential every
    /// clone of it would take, so the recipe removes what it left and
    /// this is what says the recipe did.
    keys: bool,
    /// What the guest holds at `/etc/niwa-drill-image`, on one line.
    /// A derived image's whole pin is this; an image from a registry
    /// leaves none and answers `none`.
    stamp: String,
}

impl Witness {
    /// Where one image's reading is kept, from the repository root.
    fn at(repo: &Path, state: &str) -> PathBuf {
        repo.join(crate::real::UNDER)
            .join(format!("witness-{state}.json"))
    }

    fn cached(repo: &Path, state: &str) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(Self::at(repo, state)).ok()?).ok()
    }

    fn cache(&self, repo: &Path, state: &str) -> Result<(), String> {
        let at = Self::at(repo, state);
        if let Some(above) = at.parent() {
            std::fs::create_dir_all(above).map_err(|error| error.to_string())?;
        }
        let rendered = serde_json::to_string(self).map_err(|error| error.to_string())?;
        std::fs::write(at, rendered).map_err(|error| error.to_string())
    }

    /// Boot one clone of the pinned image and ask it everything at
    /// once. The guest is taken away whatever it answered.
    fn read(repo: &Path, image: &crate::images::Image) -> Result<Self, Unbooted> {
        let under = repo.join(crate::real::UNDER);
        let share = under.join("witness-payload");
        std::fs::create_dir_all(&share).map_err(|error| {
            Unbooted::Cold(format!("{} was not made: {error}", share.display()))
        })?;
        std::fs::write(share.join(MOUNTED), MOUNTED)
            .map_err(|error| Unbooted::Cold(format!("the payload was not laid: {error}")))?;
        let pin = vm::drive::Pin {
            image: &image.name(),
            user: &image.user,
            password: &image.password,
        };
        let name = vm::drive::named(&format!("witness-{}", image.state), 0);
        let running = vm::drive::Running::boot(&pin, &name, &share, &under.join("keys"))?;
        // The key this run put there is the one key the account may
        // hold. Anything beside it came with the image, which is a
        // credential every clone of that image would take.
        let ours = std::fs::read_to_string(running.key.with_extension("pub"))
            .map(|held| held.trim().to_string())
            .unwrap_or_default();
        let answered = vm::drive::asked(
            &running.host(&image.user),
            &running.key,
            &format!(
                "sw_vers -productVersion; sw_vers -buildVersion; \
                 sudo -n true && echo yes || echo no; \
                 launchctl print gui/$(id -u) >/dev/null 2>&1 && echo yes || echo no; \
                 [ -f '{}/{MOUNTED}' ] && echo yes || echo no; \
                 [ \"$({strangers})\" = 0 ] && echo yes || echo no; \
                 (cat {STAMP} 2>/dev/null || echo none) | tr '\\n' ' '; echo",
                crate::real::SHARE,
                strangers = strangers(&ours)
            ),
        );
        running.taken(false);
        let answered = answered.map_err(Unbooted::Cold)?;
        let lines: Vec<&str> = answered
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        let [product, build, sudo, session, payload, keys, stamp] = lines.as_slice() else {
            return Err(Unbooted::Cold(format!(
                "the guest answered {} lines and the witness asks seven · {}",
                lines.len(),
                answered.trim()
            )));
        };
        Ok(Self {
            image: image.name(),
            tart: vm::PIN.to_string(),
            build: (*build).to_string(),
            product: (*product).to_string(),
            sudo: *sudo == "yes",
            session: *session == "yes",
            payload: *payload == "yes",
            keys: *keys == "yes",
            stamp: (*stamp).to_string(),
        })
    }

    /// Check 5, as the boot answered it. A guest that answered at all
    /// is a guest the permission let this process reach.
    fn gate() -> Found {
        Found::Well(
            "✓ local network · a clone answered on port 22 · the permission is \
             granted to whatever is running the drills"
                .to_string(),
        )
    }

    /// Check 6, as this image's boot answered it.
    fn told(&self, repo: &Path, images: &Images, image: &crate::images::Image) -> Found {
        let doing = format!("reading the {} image on a guest of its own", image.state);
        let mut missing = Vec::new();
        if !self.sudo {
            missing.push("the account cannot raise its rights without a password".to_string());
        }
        if !self.session {
            missing.push("the guest holds no live login session".to_string());
        }
        if !self.payload {
            missing.push("the payload share did not arrive".to_string());
        }
        if !self.keys {
            missing.push(
                "the account holds a key this run did not put there, so the image ships a \
                 credential"
                    .to_string(),
            );
        }
        if let Some(happened) = self.unstamped(repo, images, image) {
            missing.push(happened);
        }
        if !missing.is_empty() {
            return Found::Ill(refusal(
                &doing,
                &missing.join(", "),
                &format!(
                    "read the image against drills/images.luau, then run {} doctor --fresh",
                    crate::report::DRILLS
                ),
            ));
        }
        let pinned = if image.recipe.is_some() {
            " · the stamp is the recipe this tree holds, over the base it pins"
        } else {
            ""
        };
        match &image.build {
            Some(held) if held != &self.build => Found::Ill(refusal(
                &doing,
                &format!("the guest reports {} and {FILE} pins {held}", self.build),
                "move the pin, or take the image that no longer matches it off this computer",
            )),
            Some(_) => Found::Well(format!(
                "✓ witness · {} · macOS {} ({}) · key-only ssh, sudo -n, a \
                 live login session, the payload share and no key but this run's all answered{pinned}",
                image.state, self.product, self.build
            )),
            // A number nobody read is not a pin, so the boot that
            // read one says which line to write it on.
            None => Found::Well(format!(
                "✓ witness · {} · macOS {} ({}) · key-only ssh, sudo -n, a \
                 live login session, the payload share and no key but this run's all answered{pinned} · {FILE} pins \
                 no build yet; write build = \"{}\" on the {} image",
                image.state, self.product, self.build, self.build, image.state
            )),
        }
    }

    /// Why the guest is not the image the recipe builds, if it is not.
    ///
    /// An image built on this computer has no digest to pin, so the
    /// stamp its recipe left inside it is the whole pin: the digest of
    /// the recipe as this tree holds it, and the digest of the base it
    /// was built from. An image from a registry is pinned by that
    /// digest and leaves no stamp.
    fn unstamped(
        &self,
        repo: &Path,
        images: &Images,
        image: &crate::images::Image,
    ) -> Option<String> {
        image.recipe.as_ref()?;
        let wanted = match images.stamp(repo, &image.state) {
            Ok(wanted) => flat(&wanted),
            Err(refused) => return Some(refused),
        };
        let held = flat(&self.stamp);
        if held == wanted {
            return None;
        }
        Some(format!(
            "the guest holds {STAMP} \"{held}\" and this tree's recipe makes \"{wanted}\""
        ))
    }
}

/// How many keys the guest's account holds that this run did not put
/// there.
///
/// The count comes off `wc` rather than off `grep -c`, because grep
/// exits 1 when it matches nothing and the count that matters here is
/// nought. An account with no `authorized_keys` at all answers nought
/// too, which is the image a recipe left clean.
fn strangers(ours: &str) -> String {
    format!(
        "grep -v -F -x {} ~/.ssh/authorized_keys 2>/dev/null | wc -l | tr -d ' '",
        crate::transport::quoted(ours)
    )
}

/// A stamp on one line, however many the file holds and however the
/// guest's `tr` left the end of it.
fn flat(stamp: &str) -> String {
    stamp.split_whitespace().collect::<Vec<&str>>().join(" ")
}

/// The file the payload share is proved by. It is the runner's own
/// and nothing on the guest reads it.
const MOUNTED: &str = "witness";

/// What a person does about the Local Network permission, named for
/// the application macOS attributes the grant to.
///
/// macOS grants it to the application a process is running inside
/// rather than to the process, so the nearest bundle above this
/// process is the one whose switch has to be turned on. A daemon with
/// no bundle above it cannot be granted from a dialog at all, and
/// says so rather than naming something that will not work.
fn granting() -> String {
    let pane =
        "open \"x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork\"";
    responsible().map_or_else(
        || {
            format!(
                "nothing above this process is an application, so no dialog can grant it · run \
                 the drills from a terminal application and grant it there · {pane}"
            )
        },
        |app| format!("turn Local Network on for {app} · {pane}"),
    )
}

/// The nearest application bundle above this process.
fn responsible() -> Option<String> {
    let mut pid = std::process::id();
    // A process tree is shallow and the walk ends at launchd, so a
    // bound of a dozen is far past any real one and ends a loop a
    // reused pid could otherwise make.
    for _ in 0..12 {
        let transcript = crate::spawn::piped(ps(pid), None, crate::spawn::ASKING).ok()?;
        let held = transcript.text.trim();
        let (parent, command) = held.split_once(char::is_whitespace)?;
        if let Some((bundle, _)) = command.split_once(".app/") {
            let name = bundle.rsplit('/').next()?;
            return Some(format!("{name}.app"));
        }
        pid = parent.trim().parse().ok()?;
        if pid <= 1 {
            return None;
        }
    }
    None
}

/// `ps -o ppid=,comm= -p <pid>`: one process's parent and the file it
/// was launched from.
fn ps(pid: u32) -> std::process::Command {
    let mut spawned = std::process::Command::new("/bin/ps");
    spawned
        .arg("-o")
        .arg("ppid=,comm=")
        .arg("-p")
        .arg(pid.to_string());
    spawned
}

/// Every machine this computer holds, image and clone alike.
fn machines() -> Result<Vec<vm::Listed>, String> {
    let doing = "reading the machines on this computer";
    let printed =
        crate::spawn::ran(vm::tart(&vm::list()), None, crate::spawn::ASKING).map_err(|failed| {
            if failed.happened.is_empty() {
                refusal(
                    doing,
                    &format!("tart list exited {}", failed.code),
                    "run tart list by hand and fix what it says",
                )
            } else {
                refusal(
                    doing,
                    "tart did not run; nothing on the PATH answers to that name",
                    "install it with brew install cirruslabs/cli/tart",
                )
            }
        })?;
    vm::listed(&printed)
        .map_err(|happened| refusal(doing, &happened, "run tart list --format json by hand"))
}

/// Where tart keeps its images and clones. `TART_HOME` moves the
/// store, and the disk this tier needs is the disk under the store
/// rather than the one under the checkout.
fn store() -> PathBuf {
    std::env::var_os("TART_HOME").map_or_else(
        || {
            std::env::var_os("HOME").map_or_else(
                || PathBuf::from("/"),
                |home| PathBuf::from(home).join(".tart"),
            )
        },
        PathBuf::from,
    )
}

/// `df -k <path>`, in blocks of a thousand and twenty-four, because a
/// human-readable column is a screen and not an interface.
fn df(store: &Path) -> std::process::Command {
    let mut spawned = std::process::Command::new("/bin/df");
    spawned.arg("-k").arg(store);
    spawned
}

/// How many gigabytes are free where tart keeps its machines.
///
/// The fourth column of df's second line is what is available, in
/// blocks of a thousand and twenty-four. A mount point holding a
/// space is why the columns are counted from the left and never from
/// the right.
fn spare(printed: &str) -> Result<u64, String> {
    let row = printed
        .lines()
        .nth(1)
        .ok_or_else(|| "df printed no filesystem at all".to_string())?;
    let available = row
        .split_ascii_whitespace()
        .nth(3)
        .ok_or_else(|| format!("df printed a row this cannot read: {row}"))?;
    available
        .parse::<u64>()
        .map(|blocks| blocks / (1024 * 1024))
        .map_err(|_| format!("df named {available} blocks free, which is no number"))
}

/// The pins are the whole list of machines a scenario may ask for, so
/// a doctor that could not read them has nothing to report.
pub fn unread(detail: &str) -> String {
    refusal(
        "reading the images a real-world drill runs on",
        detail,
        "check the file against drills/images.luau, then run \
         cargo run -q -p drills-runner --bin drills -- doctor again",
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// What `df -k` prints for the volume tart's store sits on. The
    /// columns past the fourth differ between filesystems, and the
    /// last one is a path that may hold a space, so the reading counts
    /// from the left.
    const DF: &str = "Filesystem   1024-blocks      Used Available Capacity iused      ifree %iused  Mounted on\n\
                      /dev/disk3s1   971350180 107706836 816753612    12%  878016 8167536120    0%   /System/Volumes/Data\n";

    #[test]
    fn the_free_space_is_the_fourth_column_in_gigabytes() {
        assert_eq!(spare(DF).unwrap(), 778);
    }

    /// A df that answered with nothing, or with something else, is a
    /// refusal: reporting nought gigabytes free would fail the check
    /// for the wrong reason, and reporting plenty would pass it for
    /// one.
    #[test]
    fn a_df_that_cannot_be_read_is_a_refusal() {
        // Each malformed df fails for its own reason, and the refusal
        // names which: no filesystem row at all, a row too short to
        // read a fourth column from, or a fourth column that is not a
        // number. A test that read only `is_err` would pass on one
        // reason standing in for another.
        assert!(
            spare("Filesystem\n")
                .unwrap_err()
                .contains("no filesystem at all")
        );
        assert!(
            spare("Filesystem\n/dev/disk3s1 971350180\n")
                .unwrap_err()
                .contains("a row this cannot read")
        );
        assert_eq!(
            spare("Filesystem\na b c not-a-number e\n").unwrap_err(),
            "df named not-a-number blocks free, which is no number"
        );
    }

    /// `df` is asked in blocks rather than in the column a person
    /// reads, and it is asked about the store rather than the
    /// checkout.
    #[test]
    fn the_disk_is_asked_about_where_tart_keeps_its_machines() {
        let spawned = df(Path::new("/Users/saru/.tart"));
        let argv: Vec<String> = spawned
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(spawned.get_program(), "/bin/df");
        assert_eq!(argv, ["-k", "/Users/saru/.tart"]);
    }

    /// A clone from an earlier run is red with its size and its
    /// state, because a run that met one would fail in the middle and
    /// blame the scenario it was on.
    #[test]
    fn a_leftover_clone_is_named_with_its_size_and_its_state() {
        let machines = vm::listed(
            r#"[{ "State": "running", "Source": "local", "Disk": 50,
                  "Name": "drill-four-answers-7", "Size": 4, "Running": true }]"#,
        )
        .unwrap();
        let Found::Ill(report) = standing(&machines) else {
            panic!("a leftover is red");
        };
        assert!(
            report.contains("drill-four-answers-7 (4 GB, running)"),
            "{report}"
        );
        assert!(report.contains("tart delete <name>"), "{report}");
    }

    #[test]
    fn a_computer_with_no_clones_left_is_one_green_line() {
        let Found::Well(line) = standing(&[]) else {
            panic!("no leftovers is green");
        };
        assert_eq!(line, "✓ machines · no drill clone is left standing");
    }

    /// A derived image is present or absent like any other, and the
    /// line that says it is here names the boot that reads its stamp.
    #[test]
    fn a_derived_image_that_is_here_names_the_reading_of_its_stamp() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        let machines = vm::listed(
            r#"[{ "State": "stopped", "Source": "local", "Disk": 50,
                  "Name": "niwa-lived-in-sequoia", "Size": 41, "Running": false }]"#,
        )
        .unwrap();
        let found = present(&images, repo, &machines);
        let Some(Found::Well(line)) = found
            .into_iter()
            .find(|held| matches!(held, Found::Well(line) if line.contains("lived-in")))
        else {
            panic!("an image that is here is one green line");
        };
        assert!(line.contains("drills/images/lived-in.sh"), "{line}");
        assert!(line.contains("the witness reads its stamp"), "{line}");
    }

    /// The stamp is the whole pin of an image built here, so a guest
    /// holding another one is a guest this tree did not build. The
    /// two are compared as one line, whatever the guest's own `tr`
    /// left on the end of what it read.
    #[test]
    fn a_guest_holding_another_stamp_is_not_the_image_the_recipe_makes() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        let lived_in = images.state("lived-in").unwrap();
        let held = |stamp: &str| Witness {
            image: lived_in.name(),
            tart: vm::PIN.to_string(),
            build: "24G720".to_string(),
            product: "15.7.7".to_string(),
            sudo: true,
            session: true,
            payload: true,
            keys: true,
            stamp: stamp.to_string(),
        };
        let wanted = images.stamp(repo, "lived-in").unwrap();
        assert!(
            held(&format!("{} ", flat(&wanted)))
                .unstamped(repo, &images, lived_in)
                .is_none()
        );
        let refused = held("none")
            .unstamped(repo, &images, lived_in)
            .expect("a guest that holds no stamp is not the image");
        assert!(refused.contains(STAMP), "{refused}");
        // An image from a registry is pinned by its digest, so the
        // stamp it does not hold is not asked about.
        assert!(
            held("none")
                .unstamped(repo, &images, images.state("factory-new").unwrap())
                .is_none()
        );
    }

    /// An image nobody pulled is red, and the four questions name the
    /// command that puts it here.
    #[test]
    fn an_image_that_is_not_here_names_how_to_get_it() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        let reports: Vec<String> = present(&images, repo, &[])
            .into_iter()
            .filter_map(|held| match held {
                Found::Ill(report) => Some(report),
                Found::Well(_) => None,
            })
            .collect();
        assert_eq!(reports.len(), 2);
        assert!(reports[0].contains("tart pull ghcr.io/"), "{}", reports[0]);
        assert!(
            reports[1].contains("drills/images/lived-in.sh"),
            "{}",
            reports[1]
        );
    }
}
