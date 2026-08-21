//! `drills doctor`: what this computer has to be before a real-world
//! run means anything.
//!
//! A real-world scenario costs minutes and a guest. A run that starts
//! on a computer with the wrong tart, no image, no room on the disk or
//! yesterday's clones still standing fails somewhere in the middle and
//! reports it as niwa's fault. Every check here is one of those, asked
//! before anything boots.
//!
//! Two of the checks cannot be made without booting a guest, and this
//! file says so by name rather than leaving them out. A doctor that
//! quietly checked four things and printed a clean bill would be
//! claiming six.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use crate::images::{FILE, Images, STAMP};
use crate::vm;

/// How long one reading of this computer may take. `tart list` walks
/// the image store and `df` asks the kernel; thirty seconds is far
/// past either and ends a tart that has wedged.
const ASK: Duration = Duration::from_secs(30);

/// What one check found.
enum Found {
    /// It holds, and this is the one line that says so.
    Well(String),
    /// It does not, in the four questions.
    Ill(String),
    /// It cannot be asked on this computer yet, and this is why.
    Unasked { check: String, why: String },
}

/// What the person asked `drills doctor` for.
pub struct Asked {
    /// Print one derived image's stamp, and make no other check.
    pub stamp: Option<String>,
    /// Boot the witness again rather than reading the cached one.
    pub fresh: bool,
    /// Delete every clone an earlier run left standing.
    pub reap: bool,
    /// Harvest what one base state's image moves on its own.
    pub churn: Option<String>,
}

/// `drills doctor`, in the one of its four shapes that was asked for.
pub fn verb(repo: &Path, asked: &Asked) -> ExitCode {
    if let Some(state) = &asked.stamp {
        return stamp(repo, state);
    }
    if let Some(state) = &asked.churn {
        return churn(repo, state);
    }
    if asked.reap {
        return reap(repo);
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
    // One boot answers the last two: the gate is what a clone that
    // took an address and then refused port 22 at once is, and every
    // property of a running guest is read on the guest that proved
    // there is no gate.
    let (gate, witness) = booted(repo, &images, fresh);
    found.push(gate);
    found.push(witness);

    let mut ill = 0usize;
    let mut unasked = 0usize;
    for held in &found {
        match held {
            Found::Well(line) => println!("{line}"),
            Found::Ill(report) => {
                ill += 1;
                println!("{report}");
            }
            Found::Unasked { check, why } => {
                unasked += 1;
                println!("· {check} · not yet checkable on this machine");
                println!("  {why}");
            }
        }
    }
    println!(
        "{} check{} · {ill} failed · {unasked} not yet checkable",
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
    let Ok(transcript) = crate::spawn::piped(vm::tart(&vm::version()), None, ASK) else {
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
        // The churn list is harvested from a boot, so an image can
        // be here with none frozen yet. A doctor that named the file
        // either way would be claiming a reading nobody made.
        let churn = if crate::churn::frozen(repo, &image.churn) {
            format!("churn {} is frozen", image.churn)
        } else {
            format!(
                "no churn is frozen yet; harvest it with drills doctor --churn {}",
                image.state
            )
        };
        found.push(Found::Well(format!(
            "✓ image · {} · {name} is here · reached as {} · {churn}",
            image.state, image.user
        )));
        let Some(recipe) = &image.recipe else {
            continue;
        };
        // The digest is the whole pin for an image from a registry, so
        // its name being here is the check. A derived image has no
        // digest, and the stamp that stands in for one is inside it.
        let why = match images.stamp(repo, &image.state) {
            Ok(wanted) => format!(
                "{STAMP} is inside the guest, and reading it needs a boot · {recipe} has to have left: {}",
                wanted.replace('\n', " · ").trim_end_matches(" · ")
            ),
            Err(refusal) => refusal,
        };
        found.push(Found::Unasked {
            check: format!("the {} image's stamp", image.state),
            why,
        });
    }
    found
}

/// Check 3: room for the guests.
fn room() -> Found {
    let doing = "checking the disk against the real-world budget";
    let store = store();
    let Ok(transcript) = crate::spawn::piped(df(&store), None, ASK) else {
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

/// Checks 5 and 6, which are one boot.
///
/// The gate has no interface to read, so the reading is operational:
/// a clone that takes a DHCP lease and then refuses port 22 at once
/// is the Local Network permission, and a clone that takes a lease
/// and never answers is still booting. Every other property the
/// catalog stands on is a property of a running guest, so the guest
/// that proved there is no gate is the one they are read on.
fn booted(repo: &Path, images: &Images, fresh: bool) -> (Found, Found) {
    let doing = "reading the pinned image on a guest of its own";
    let Some(image) = images.state(WITNESSED) else {
        return (
            Found::Ill(refusal(
                doing,
                &format!("{FILE} pins no base state called \"{WITNESSED}\""),
                "name it there, then run drills doctor again",
            )),
            Found::Ill(refusal(doing, "there was no image to boot", "the same")),
        );
    };
    let held = Witness::cached(repo);
    if !fresh
        && let Some(held) = &held
        && held.image == image.name()
        && held.tart == vm::PIN
    {
        return (Witness::gate(), held.told(image));
    }
    let witness = Witness::read(repo, image);
    match witness {
        Ok(witness) => {
            let _ = witness.cache(repo);
            (Witness::gate(), witness.told(image))
        }
        Err(Refused::Gate(happened)) => (
            Found::Ill(refusal(
                "checking the Local Network permission",
                &happened,
                &granting(),
            )),
            Found::Ill(refusal(
                doing,
                "the guest could not be reached, so nothing on it was read",
                "grant the Local Network permission, then run drills doctor again",
            )),
        ),
        Err(Refused::Boot(happened)) => (
            Found::Ill(refusal(
                "checking the Local Network permission",
                &format!(
                    "the witness guest never came up, so the grant was never tested: {happened}"
                ),
                "run drills doctor --fresh again once the guest boots",
            )),
            Found::Ill(refusal(doing, &happened, "run drills doctor --fresh again")),
        ),
    }
}

/// The base state the witness is read on. It is the image every other
/// one is built from, so a property that fails here fails everywhere.
const WITNESSED: &str = "factory-new";

/// Why a witness could not be read.
enum Refused {
    /// The guest took an address and the operating system refused the
    /// route. That is the grant and not the guest.
    Gate(String),
    Boot(String),
}

/// What one boot of the pinned image proved.
///
/// It is cached against the image and the tart that booted it,
/// because those two are the whole of what it is a reading of. A
/// third boot of the same pair would say the same thing and cost
/// three and a half minutes.
#[derive(serde::Serialize, serde::Deserialize)]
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
}

impl Witness {
    /// Where the reading is kept, from the repository root.
    fn at(repo: &Path) -> PathBuf {
        repo.join(crate::real::UNDER).join("witness.json")
    }

    fn cached(repo: &Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(Self::at(repo)).ok()?).ok()
    }

    fn cache(&self, repo: &Path) -> Result<(), String> {
        let at = Self::at(repo);
        if let Some(above) = at.parent() {
            std::fs::create_dir_all(above).map_err(|error| error.to_string())?;
        }
        let rendered = serde_json::to_string(self).map_err(|error| error.to_string())?;
        std::fs::write(at, rendered).map_err(|error| error.to_string())
    }

    /// Boot one clone of the pinned image and ask it everything at
    /// once. The guest is taken away whatever it answered.
    fn read(repo: &Path, image: &crate::images::Image) -> Result<Self, Refused> {
        let under = repo.join(crate::real::UNDER);
        let share = under.join("witness-payload");
        std::fs::create_dir_all(&share)
            .map_err(|error| Refused::Boot(format!("{} was not made: {error}", share.display())))?;
        std::fs::write(share.join(MOUNTED), MOUNTED)
            .map_err(|error| Refused::Boot(format!("the payload was not laid: {error}")))?;
        let pin = vm::drive::Pin {
            image: &image.name(),
            user: &image.user,
            password: &image.password,
        };
        let name = vm::drive::named("witness", 0);
        let mut running = vm::drive::Running::boot(&pin, &name, &share, &under.join("keys"))
            .map_err(|happened| {
                if happened.contains("Local Network") {
                    Refused::Gate(happened)
                } else {
                    Refused::Boot(happened)
                }
            })?;
        let answered = vm::drive::asked(
            &running.host(&image.user),
            &running.key,
            &format!(
                "sw_vers -productVersion; sw_vers -buildVersion; \
                 sudo -n true && echo yes || echo no; \
                 launchctl print gui/$(id -u) >/dev/null 2>&1 && echo yes || echo no; \
                 [ -f '{}/{MOUNTED}' ] && echo yes || echo no",
                crate::real::SHARE
            ),
        );
        let taken = running.take_away(&[vm::drive::Teardown::Stop, vm::drive::Teardown::Delete]);
        let _ = std::fs::remove_file(&running.key);
        let _ = std::fs::remove_file(running.key.with_extension("pub"));
        for happened in taken {
            eprintln!("  {happened}");
        }
        let answered = answered.map_err(Refused::Boot)?;
        let lines: Vec<&str> = answered
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        let [product, build, sudo, session, payload] = lines.as_slice() else {
            return Err(Refused::Boot(format!(
                "the guest answered {} lines and the witness asks five \u{b7} {}",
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
        })
    }

    /// Check 5, as the boot answered it. A guest that answered at all
    /// is a guest the permission let this process reach.
    fn gate() -> Found {
        Found::Well(
            "\u{2713} local network \u{b7} a clone answered on port 22 \u{b7} the permission is \
             granted to whatever is running the drills"
                .to_string(),
        )
    }

    /// Check 6, as the boot answered it.
    fn told(&self, image: &crate::images::Image) -> Found {
        let doing = "reading the pinned image on a guest of its own";
        let mut missing = Vec::new();
        if !self.sudo {
            missing.push("the account cannot raise its rights without a password");
        }
        if !self.session {
            missing.push("the guest holds no live login session");
        }
        if !self.payload {
            missing.push("the payload share did not arrive");
        }
        if !missing.is_empty() {
            return Found::Ill(refusal(
                doing,
                &missing.join(", "),
                "read the image against drills/images.luau, then run drills doctor --fresh",
            ));
        }
        match &image.build {
            Some(pinned) if pinned != &self.build => Found::Ill(refusal(
                doing,
                &format!("the guest reports {} and {FILE} pins {pinned}", self.build),
                "move the pin, or take the image that no longer matches it off this computer",
            )),
            Some(_) => Found::Well(format!(
                "\u{2713} witness \u{b7} macOS {} ({}) \u{b7} key-only ssh, sudo -n, a live login \
                 session and the payload share all answered",
                self.product, self.build
            )),
            // A number nobody read is not a pin, so the boot that
            // read one says which line to write it on.
            None => Found::Well(format!(
                "\u{2713} witness \u{b7} macOS {} ({}) \u{b7} key-only ssh, sudo -n, a live login \
                 session and the payload share all answered \u{b7} {FILE} pins no build yet; write \
                 build = \"{}\" on the {} image",
                self.product, self.build, self.build, image.state
            )),
        }
    }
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
                "nothing above this process is an application, so no dialog can grant it \u{b7} run \
                 the drills from a terminal application and grant it there \u{b7} {pane}"
            )
        },
        |app| format!("turn Local Network on for {app} \u{b7} {pane}"),
    )
}

/// The nearest application bundle above this process.
fn responsible() -> Option<String> {
    let mut pid = std::process::id();
    // A process tree is shallow and the walk ends at launchd, so a
    // bound of a dozen is far past any real one and ends a loop a
    // reused pid could otherwise make.
    for _ in 0..12 {
        let transcript = crate::spawn::piped(ps(pid), None, ASK).ok()?;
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

/// `drills doctor --reap`: take away every clone an earlier run left
/// standing.
///
/// It is never automatic. A kept machine is kept because somebody is
/// going to read it, and a run that swept one away on its way past
/// would take the evidence with it.
fn reap(repo: &Path) -> ExitCode {
    let machines = match machines() {
        Ok(machines) => machines,
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::FAILURE;
        }
    };
    let left = vm::leftovers(&machines);
    if left.is_empty() {
        println!("\u{2713} machines \u{b7} no drill clone is left standing");
        return ExitCode::SUCCESS;
    }
    let mut failed = 0usize;
    for held in left {
        let mut taken = Vec::new();
        if held.running {
            taken.push(vm::drive::stop(&held.name));
        }
        taken.push(vm::drive::delete(&held.name));
        let mut trouble = None;
        for argv in &taken {
            if let Err(happened) = ran(argv) {
                trouble = Some(happened);
                break;
            }
        }
        match trouble {
            None => {
                let keys = repo.join(crate::real::UNDER).join("keys");
                let _ = std::fs::remove_file(keys.join(&held.name));
                let _ = std::fs::remove_file(keys.join(format!("{}.pub", held.name)));
                println!(
                    "\u{2713} {} \u{b7} taken away ({} GB freed)",
                    held.name, held.size
                );
            }
            Some(happened) => {
                failed += 1;
                println!(
                    "{}",
                    refusal(
                        &format!("taking away {}", held.name),
                        &happened,
                        "run tart delete <name> by hand and fix what it says",
                    )
                );
            }
        }
    }
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn ran(argv: &[String]) -> Result<(), String> {
    let transcript =
        crate::spawn::piped(vm::tart(argv), None, ASK).map_err(|trouble| trouble.happened)?;
    if transcript.code == 0 {
        return Ok(());
    }
    Err(format!(
        "tart {} exited {} \u{b7} {}",
        argv.join(" "),
        transcript.code,
        transcript.text.trim()
    ))
}

/// `drills doctor --churn`: read what one base state's image moves
/// while nothing else is running.
///
/// The list a law is held to is harvested rather than written down
/// from memory. The guest is booted, settled, marked, left alone for
/// five minutes with one login shell opened and closed, and marked
/// again. What moved between the two marks is what macOS does on its
/// own, and it is what `drills/churn/<state>.luau` freezes.
///
/// niwa is on the guest's disk and never runs. A path that moved here
/// moved because the operating system moved it.
///
/// What is already frozen is left out of the report: the first
/// harvest of an image reads everything, and every harvest after it
/// reads what the frozen list does not yet name. A harvest that finds
/// nothing is the list holding.
fn churn(repo: &Path, state: &str) -> ExitCode {
    match harvested(repo, state) {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!("{refusal}");
            ExitCode::FAILURE
        }
    }
}

/// How long the guest is left alone between the two marks.
///
/// It is five minutes because that is longer than any scenario in the
/// catalog, so a path that has not moved inside it will not move
/// inside one.
const WINDOW: Duration = Duration::from_mins(5);

fn harvested(repo: &Path, state: &str) -> Result<String, String> {
    use std::fmt::Write as _;
    let unharvested = |detail: &str| {
        refusal(
            "harvesting what the image moves on its own",
            detail,
            "run drills doctor --churn <state> again",
        )
    };
    let images = Images::load(repo).map_err(|refused| unread(&refused))?;
    let image = images
        .state(state)
        .ok_or_else(|| unharvested(&format!("{FILE} pins no base state called \"{state}\"")))?;
    let (niwa, contracts) = crate::equipment()?;
    let tier = crate::real::Run::open(
        &crate::real::Tier {
            world: crate::machine::World::Real,
            vms: 1,
            keep: false,
        },
        &niwa,
    )?;
    let pin = vm::drive::Pin {
        image: &image.name(),
        user: &image.user,
        password: &image.password,
    };
    let name = vm::drive::named(&format!("churn-{state}"), 0);
    let mut running = vm::drive::Running::boot(&pin, &name, tier.payload(), tier.keys())
        .map_err(|happened| unharvested(&happened))?;
    let host = running.host(&image.user);
    let frozen = crate::churn::load(repo, &image.churn)?;
    let held = read_the_window(&contracts, &niwa, &running, &image.user, &host, frozen);
    for happened in running.take_away(&[vm::drive::Teardown::Stop, vm::drive::Teardown::Delete]) {
        eprintln!("  {happened}");
    }
    let _ = std::fs::remove_file(&running.key);
    let _ = std::fs::remove_file(running.key.with_extension("pub"));
    let moved = held?;
    let mut report = format!(
        "{} path{} moved on {state} in {} minutes that {}/{}.luau does not already name, with \
         niwa absent\n",
        moved.len(),
        if moved.len() == 1 { "" } else { "s" },
        WINDOW.as_secs() / 60,
        crate::churn::DIRECTORY,
        image.churn
    );
    for line in &moved {
        let _ = writeln!(report, "  {line}");
    }
    let _ = writeln!(
        report,
        "freeze what is the operating system's in {}/{}.luau, each path with the mechanism that \
         moves it",
        crate::churn::DIRECTORY,
        image.churn
    );
    Ok(report)
}

/// The two marks, five minutes apart, and what moved between them.
fn read_the_window(
    contracts: &crate::contract::Contracts,
    niwa: &Path,
    running: &vm::drive::Running,
    user: &str,
    host: &str,
    frozen: Vec<String>,
) -> Result<Vec<String>, String> {
    let guest = crate::machine::Guest {
        vm: running.name.clone(),
        host: host.to_string(),
        key: running.key.clone(),
        home: PathBuf::from("/Users").join(user),
        payload: PathBuf::from(crate::real::SHARE),
        churn: frozen,
        // A harvest runs no scenario and installs nothing: what it
        // reads is the machine moving on its own.
        release: None,
    };
    let machine = crate::machine::Machine::new(
        "churn",
        contracts,
        Vec::new(),
        niwa,
        &[],
        crate::machine::World::Real,
        Some(guest),
    )?;
    let before = machine.mark()?;
    // A person logs in and out of a machine, and a shell that opened
    // and closed is the smallest thing that stands for it. Anything
    // more would be the harness moving the machine rather than the
    // machine moving itself.
    std::thread::sleep(WINDOW / 2);
    vm::drive::asked(host, &running.key, "zsh -lc true")?;
    std::thread::sleep(WINDOW / 2);
    let after = machine.mark()?;
    Ok(crate::laws::snapshot::diff(&before, &after)
        .iter()
        .map(crate::laws::snapshot::Change::spoken)
        .collect())
}

/// Every machine this computer holds, image and clone alike.
fn machines() -> Result<Vec<vm::Listed>, String> {
    let doing = "reading the machines on this computer";
    let transcript = crate::spawn::piped(vm::tart(&vm::list()), None, ASK).map_err(|_| {
        refusal(
            doing,
            "tart did not run; nothing on the PATH answers to that name",
            "install it with brew install cirruslabs/cli/tart",
        )
    })?;
    if transcript.code != 0 {
        return Err(refusal(
            doing,
            &format!("tart list exited {}", transcript.code),
            "run tart list by hand and fix what it says",
        ));
    }
    vm::listed(&transcript.text)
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

/// The four questions, in order. Nothing doctor reads is changed by
/// reading it, so the fourth answer is the same every time.
fn refusal(doing: &str, happened: &str, next: &str) -> String {
    format!("✗ {doing}\n  {happened}\n  {next}\n  nothing was touched")
}

/// The pins are the whole list of machines a scenario may ask for, so
/// a doctor that could not read them has nothing to report.
fn unread(detail: &str) -> String {
    refusal(
        "reading the images a real-world drill runs on",
        detail,
        "check the file against drills/images.luau, then run drills doctor again",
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
        assert!(spare("Filesystem\n").is_err());
        assert!(spare("Filesystem\n/dev/disk3s1 971350180\n").is_err());
        assert!(spare("Filesystem\na b c not-a-number e\n").is_err());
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
    /// stamp that says it is the right one is named as a reading this
    /// computer cannot make.
    #[test]
    fn a_derived_image_that_is_here_still_owes_its_stamp() {
        let repo = Path::new(crate::REPO);
        let images = Images::load(repo).unwrap();
        let machines = vm::listed(
            r#"[{ "State": "stopped", "Source": "local", "Disk": 50,
                  "Name": "niwa-lived-in-sequoia", "Size": 41, "Running": false }]"#,
        )
        .unwrap();
        let found = present(&images, repo, &machines);
        let stamped = found
            .iter()
            .find_map(|held| match held {
                Found::Unasked { check, why } if check.contains("lived-in") => Some(why.clone()),
                _ => None,
            })
            .unwrap();
        assert!(stamped.contains(STAMP), "{stamped}");
        assert!(stamped.contains("recipe sha256:"), "{stamped}");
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
                _ => None,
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
