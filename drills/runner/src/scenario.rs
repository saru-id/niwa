//! A scenario file: the vocabulary it may use, and the strict parse
//! of the table it returns. `luau.rs` holds the strictness itself.

use std::path::Path;
use std::time::Duration;

use mlua::{Lua, Table, Value};

use crate::calls::Check;
use crate::inventory::Behavior;
use crate::luau::{broke, only, text, unknown_word};
use crate::machine::Worlds;

/// One scenario, read and ready to run.
pub struct Scenario {
    pub id: String,
    /// The base state this scenario's machine starts from, as
    /// `drills/images.luau` pins it.
    pub base: String,
    /// The worlds this scenario runs in.
    pub worlds: Worlds,
    /// How this scenario's machine misbehaves, and when.
    pub wounds: Vec<Wound>,
    /// The claims matrix rows this scenario answers for by itself.
    pub cites: Vec<String>,
    /// What this scenario needs of the machine it runs on. A scenario
    /// that names nothing needs what every scenario has always needed:
    /// a machine nothing else has touched.
    pub needs: Vec<crate::matrix::Need>,
    /// The environment variables this scenario's machine sets on top
    /// of the ones every machine sets, in name order.
    pub knobs: Vec<(String, String)>,
    /// The shell-drill checks this scenario takes over, as `NN.C`.
    pub retires: Vec<String>,
    /// The checks it deliberately leaves with the drill.
    pub residue: Vec<Residue>,
    /// The stub machines this scenario stands, by name, each a whole
    /// machine of its own. A scenario that names none runs on one
    /// machine with no name.
    pub machines: Vec<String>,
    pub steps: Vec<Step>,
    /// The machine each step runs on, as its position in `machines`.
    /// A scenario that names no machines runs every step at position
    /// zero.
    pub on: Vec<usize>,
}

/// One check a scenario does not take over, and why.
///
/// A check that simply went missing would leave a claims matrix row
/// citing a drill nobody runs any more. This is how a scenario says
/// out loud that the drill keeps it.
pub struct Residue {
    /// The check, as `NN.C`.
    pub check: String,
    /// The claims matrix rows that go on citing it.
    pub rows: Vec<String>,
    pub why: String,
}

/// One tool wounded for one step. The runner resolves the verb
/// against that tool's contract, because only the contracts know
/// which entries a verb covers.
pub struct Wound {
    pub tool: String,
    /// The verb `on_<verb>` named.
    pub verb: Option<String>,
    pub behavior: Behavior,
    pub step: u32,
}

pub enum Step {
    /// Write this `init.luau` on the machine.
    Config(String),
    /// Lay every file of `tests/fixtures/<name>` under the machine's
    /// `~/.config/niwa`, over what stands there: a file the fixture
    /// does not hold stays. File modes do not travel, so every file
    /// lands with a new file's mode.
    Fixture(String),
    Run {
        command: Vec<String>,
        options: RunOptions,
    },
    /// One command the scenario runs on the machine by its own hand,
    /// to make a declaration true or to drift one.
    Sh(String),
    /// Run `install.sh` on the machine, the way a person runs it.
    Install(Installing),
    /// A path that must be there, or must not be.
    File { path: String, present: bool },
    /// A path that must be a directory. A log directory a job writes
    /// into is only made if it is one, and `exists()` reads a plain
    /// file just as happily.
    Dir { path: String },
    /// Text a file must hold, or must not.
    Text {
        path: String,
        needle: String,
        held: bool,
    },
    /// The permission bits a path wears, as a scenario spells them.
    Mode { path: String, mode: String },
    /// Text somewhere under a directory, or nowhere under it. An
    /// archive names its files by the digest of what is in them, so
    /// the path is not something a scenario can spell.
    Tree {
        path: String,
        needle: String,
        held: bool,
    },
    /// A question about the call ledger as it stands at this step.
    Calls {
        /// Nothing means every call.
        pattern: Option<String>,
        check: Check,
    },
}

impl Step {
    /// Does this step only ask the machine a question?
    ///
    /// The other kinds write the config or run a command, and either
    /// may move the machine. This is the one place the kinds are
    /// sorted into the two groups, so a kind added later is a decision
    /// made here rather than five readings that drifted apart.
    pub const fn asks(&self) -> bool {
        match self {
            Self::File { .. }
            | Self::Dir { .. }
            | Self::Text { .. }
            | Self::Tree { .. }
            | Self::Mode { .. }
            | Self::Calls { .. } => true,
            Self::Config(_)
            | Self::Fixture(_)
            | Self::Run { .. }
            | Self::Sh(_)
            | Self::Install(_) => false,
        }
    }

    /// Does the scenario run this step by its own hand?
    ///
    /// A hand step's calls are the scenario's, not niwa's, and the
    /// runner marks the machine so a shim tells them apart.
    pub const fn is_hand(&self) -> bool {
        matches!(self, Self::Sh(_))
    }
}

/// What the installer is told, and how it is watched.
pub struct Installing {
    /// `NIWA_VERSION`: which release to fetch. Without one the
    /// installer's own default stands, which is what a person gets.
    pub version: Option<String>,
    /// `NIWA_RELEASE_BASE`: where releases are fetched from.
    pub base: Option<String>,
    /// What follows `sh -s --` on the line a person runs, for example
    /// `--config` and the repository. `~/` in one is the machine's
    /// home, as it is in a needle.
    pub args: Vec<String>,
    /// A terminal, or plain pipes.
    ///
    /// The installer walks on with a terminal and prints the steps
    /// without one, and it decides which by opening `/dev/tty`. A run
    /// on pipes on this computer drops its controlling terminal first,
    /// so `/dev/tty` opens on a pseudo-terminal and never on pipes,
    /// whether or not the runner was started from a terminal.
    pub screen: Screen,
    /// The exit the installer is held to. A refusal the scenario
    /// expected is no failure of the step.
    pub exit: i32,
    /// Text the installer's screen must show, and text it must not.
    pub contains: Vec<String>,
    pub lacks: Vec<String>,
}

pub struct RunOptions {
    pub exit: i32,
    /// The deadline this step names. Without one the machine's own
    /// stands, because a step that has not answered is judged against
    /// the machine it is running on.
    pub deadline: Option<Duration>,
    pub snapshot: Option<String>,
    /// The call this run is killed after. Nothing here is measured
    /// against a run that carries one: it never exits on its own.
    pub kill: Option<u32>,
    pub screen: Screen,
    /// What the run reads on its own input. A verb that seals a secret
    /// takes the value there, because an argument would put it in the
    /// process list.
    pub stdin: Option<String>,
    /// Text the screen must show, and text it must not.
    pub contains: Vec<String>,
    pub lacks: Vec<String>,
}

/// Where a run's output goes.
pub enum Screen {
    /// A pseudo-terminal, and the turns the scenario takes on it. A
    /// person watching a verb has one, so this is what a run gets
    /// unless it says otherwise.
    Terminal(Vec<Turn>),
    /// Plain pipes, for a scenario about what a run with no terminal
    /// prints.
    Piped,
}

/// One turn of a conversation on the terminal.
pub enum Turn {
    Expect(String),
    Send(String),
}

/// Where the fixtures a scenario lays live, from the repository root.
pub const FIXTURES: &str = "tests/fixtures";

/// Every file of one fixture, by its path inside the fixture, with its
/// text, in path order.
///
/// A link is refused. niwa follows a link under its config and the
/// guard does not, so a fixture that held one would lay a config the
/// guard never read. Every file is text, because a config tree is.
pub fn fixture(name: &str) -> Result<Vec<(std::path::PathBuf, String)>, String> {
    fn walk(
        root: &Path,
        at: &Path,
        found: &mut Vec<(std::path::PathBuf, String)>,
    ) -> Result<(), String> {
        let unread = |error: std::io::Error| format!("{}: {error}", at.display());
        for entry in std::fs::read_dir(at).map_err(unread)? {
            let path = entry.map_err(unread)?.path();
            let kind = std::fs::symlink_metadata(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?
                .file_type();
            if kind.is_symlink() {
                return Err(format!(
                    "{} is a link, and a fixture holds none",
                    path.display()
                ));
            }
            if kind.is_dir() {
                walk(root, &path, found)?;
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let inside = path.strip_prefix(root).map_err(|error| error.to_string())?;
            found.push((inside.to_path_buf(), text));
        }
        Ok(())
    }
    let root = Path::new(crate::REPO).join(FIXTURES).join(name);
    let mut found = Vec::new();
    walk(&root, &root, &mut found)?;
    found.sort();
    Ok(found)
}

pub fn load(path: &Path) -> Result<Scenario, String> {
    let id = path
        .file_stem()
        .map(|id| id.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{} is not a scenario file", path.display()))?;
    let source =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    evaluate(&source, &id)
}

/// Evaluate the file against the vocabulary, then read what it
/// returned. The id is the file's stem, so the read can hold the
/// scenario to the name of the file it lives in.
fn evaluate(source: &str, id: &str) -> Result<Scenario, String> {
    let raised = |error: mlua::Error| format!("{id}.luau: {error}");
    let lua = crate::luau::interpreter("scenario").map_err(raised)?;
    let words = vocabulary(&lua).map_err(raised)?;
    let environment = crate::luau::environment(&lua, words, "scenario").map_err(raised)?;
    let header: Table = lua
        .load(source)
        .set_name(format!("@{id}.luau"))
        .set_environment(environment)
        .call(())
        .map_err(raised)?;
    read(&header, id)
}

/// The environment a scenario file runs in. Each word returns a plain
/// table carrying a `kind`; all the checking is here in Rust, so the
/// vocabulary stays something a person reads in one screen.
pub fn vocabulary(lua: &Lua) -> mlua::Result<Table> {
    let words = lua.create_table()?;
    words.set(
        "scenario",
        lua.create_function(|_, header: Table| Ok(header))?,
    )?;

    let given = lua.create_table()?;
    given.set(
        "config",
        lua.create_function(|lua, source: String| {
            let step = lua.create_table()?;
            step.set("kind", "config")?;
            step.set("source", source)?;
            Ok(step)
        })?,
    )?;
    given.set(
        "fixture",
        lua.create_function(|lua, name: String| {
            let step = lua.create_table()?;
            step.set("kind", "fixture")?;
            step.set("name", name)?;
            Ok(step)
        })?,
    )?;
    words.set("given", given)?;

    // A run step answers a call of its own, so `run "niwa check"` and
    // `run "niwa apply" { … }` are both whole steps.
    words.set(
        "run",
        lua.create_function(|lua, command: String| {
            let step = lua.create_table()?;
            step.set("kind", "run")?;
            step.set("command", command)?;
            let meta = lua.create_table()?;
            meta.set(
                "__call",
                lua.create_function(|_, (step, options): (Table, Table)| {
                    step.set("options", options)?;
                    Ok(step)
                })?,
            )?;
            step.set_metatable(Some(meta))?;
            Ok(step)
        })?,
    )?;

    words.set("install", install_word(lua)?)?;

    // The scenario's own hand on the machine. It is a whole step, and
    // it is not niwa: what it spawns is marked in the ledger so no
    // `expect.calls` counts it as a call niwa made.
    words.set(
        "sh",
        lua.create_function(|lua, command: String| {
            let step = lua.create_table()?;
            step.set("kind", "sh")?;
            step.set("command", command)?;
            Ok(step)
        })?,
    )?;

    words.set(
        "send",
        lua.create_function(|lua, keys: String| {
            let turn = lua.create_table()?;
            turn.set("kind", "send")?;
            turn.set("keys", keys)?;
            Ok(turn)
        })?,
    )?;

    words.set("expect", expect_word(lua)?)?;
    words.set("on", on_word(lua)?)?;

    // The stub world's behaviors, planted tool by tool. `stub` is the
    // only world a scenario names here: the real world runs a real
    // machine and has no faults to inject. Naming it pins the scenario
    // to the stub world.
    words.set(
        "stub",
        lua.create_function(|lua, tools: Table| {
            let world = lua.create_table()?;
            world.set("kind", "stub")?;
            world.set("tools", tools)?;
            Ok(world)
        })?,
    )?;
    words.set(
        "step",
        lua.create_function(|lua, number: u32| {
            let held = lua.create_table()?;
            held.set("kind", "step")?;
            held.set("number", number)?;
            Ok(held)
        })?,
    )?;
    words.set("behavior", behavior_word(lua)?)?;

    words.set("at", at_word(lua)?)?;

    // `on_<verb>` carries the verb inside the word, so a scenario names
    // it once. Every other unknown word is refused exactly as it is
    // everywhere else.
    let coining = lua.create_table()?;
    coining.set(
        "__index",
        lua.create_function(|lua, (_, word): (Table, String)| {
            let Some(verb) = word.strip_prefix("on_") else {
                return Err(unknown_word("scenario", &word));
            };
            let verb = verb.to_string();
            lua.create_function(move |_, held: Table| {
                held.set("verb", verb.clone())?;
                Ok(held)
            })
        })?,
    )?;
    words.set_metatable(Some(coining))?;
    Ok(words)
}

/// `at.step(n)` counts the run's own progress, not the scenario's. A
/// wound lands after the nth call the run makes, which is why it is a
/// word of its own and not the `step(n)` a world binding takes.
fn at_word(lua: &Lua) -> mlua::Result<Table> {
    let at = lua.create_table()?;
    at.set(
        "step",
        lua.create_function(|lua, number: u32| {
            let held = lua.create_table()?;
            held.set("kind", "call")?;
            held.set("number", number)?;
            Ok(held)
        })?,
    )?;
    Ok(at)
}

/// `on "beta" { … }`: the steps inside run on one of the machines the
/// scenario declares. It is installed by name, so the `on_<verb>`
/// coining never sees it: that answers only a word nothing installed.
fn on_word(lua: &Lua) -> mlua::Result<mlua::Function> {
    lua.create_function(|lua, machine: String| {
        lua.create_function(move |lua, steps: Table| {
            let held = lua.create_table()?;
            held.set("kind", "on")?;
            held.set("machine", machine.clone())?;
            held.set("steps", steps)?;
            Ok(held)
        })
    })
}

/// `install { … }`: day one, from the installer a person actually
/// runs. It carries no hand mark, so what the installer asks the
/// machine for is held to the contracts like every call niwa makes.
fn install_word(lua: &Lua) -> mlua::Result<mlua::Function> {
    lua.create_function(|lua, options: Table| {
        let step = lua.create_table()?;
        step.set("kind", "install")?;
        step.set("options", options)?;
        Ok(step)
    })
}

/// The five ways a tool can be wrong. `slow` takes the time it wastes;
/// the rest are told by their names.
fn behavior_word(lua: &Lua) -> mlua::Result<Table> {
    let behavior = lua.create_table()?;
    behavior.set(
        "slow",
        lua.create_function(|lua, duration: String| {
            let held = lua.create_table()?;
            held.set("how", "slow")?;
            held.set("duration", duration)?;
            Ok(held)
        })?,
    )?;
    for how in ["hold_lock", "garbage", "deny", "hang"] {
        behavior.set(
            how,
            lua.create_function(move |lua, ()| {
                let held = lua.create_table()?;
                held.set("how", how)?;
                Ok(held)
            })?,
        )?;
    }
    Ok(behavior)
}

/// `expect "text"` is a turn; `expect.file(path)`, `expect.tree(dir)`
/// and `expect.calls(pattern)` open assertions.
fn expect_word(lua: &Lua) -> mlua::Result<Table> {
    let expect = lua.create_table()?;
    expect.set("calls", calls_word(lua)?)?;
    expect.set(
        "file",
        lua.create_function(|lua, path: String| {
            let assertion = lua.create_table()?;
            assertion.set("path", path)?;
            let methods = lua.create_table()?;
            methods.set(
                "exists",
                lua.create_function(|lua, this: Table| file_step(lua, &this, true))?,
            )?;
            methods.set(
                "absent",
                lua.create_function(|lua, this: Table| file_step(lua, &this, false))?,
            )?;
            methods.set(
                "dir",
                lua.create_function(|lua, this: Table| {
                    let step = lua.create_table()?;
                    step.set("kind", "dir")?;
                    step.set("path", this.get::<String>("path")?)?;
                    Ok(step)
                })?,
            )?;
            methods.set(
                "mode",
                lua.create_function(|lua, (this, mode): (Table, String)| {
                    let step = lua.create_table()?;
                    step.set("kind", "mode")?;
                    step.set("path", this.get::<String>("path")?)?;
                    step.set("mode", mode)?;
                    Ok(step)
                })?,
            )?;
            for (word, held) in [("contains", true), ("lacks", false)] {
                methods.set(word, holding(lua, "text", held)?)?;
            }
            let meta = lua.create_table()?;
            meta.set("__index", methods)?;
            assertion.set_metatable(Some(meta))?;
            Ok(assertion)
        })?,
    )?;
    expect.set(
        "tree",
        lua.create_function(|lua, path: String| {
            let assertion = lua.create_table()?;
            assertion.set("path", path)?;
            let methods = lua.create_table()?;
            for (word, held) in [("holds", true), ("lacks", false)] {
                methods.set(word, holding(lua, "tree", held)?)?;
            }
            let meta = lua.create_table()?;
            meta.set("__index", methods)?;
            assertion.set_metatable(Some(meta))?;
            Ok(assertion)
        })?,
    )?;
    let meta = lua.create_table()?;
    meta.set(
        "__call",
        lua.create_function(|lua, (_, wanted): (Table, String)| {
            let turn = lua.create_table()?;
            turn.set("kind", "expect")?;
            turn.set("text", wanted)?;
            Ok(turn)
        })?,
    )?;
    expect.set_metatable(Some(meta))?;
    Ok(expect)
}

/// `expect.calls(pattern)` opens a query, and its four methods close
/// it into a step. The pattern is optional because one of the four is
/// about every call there is.
fn calls_word(lua: &Lua) -> mlua::Result<mlua::Function> {
    let methods = lua.create_table()?;
    methods.set(
        "count",
        lua.create_function(|lua, (this, times): (Table, u32)| {
            let step = calls_step(lua, &this, "count")?;
            step.set("times", times)?;
            Ok(step)
        })?,
    )?;
    methods.set(
        "before",
        lua.create_function(|lua, (this, other): (Table, String)| {
            let step = calls_step(lua, &this, "before")?;
            step.set("other", other)?;
            Ok(step)
        })?,
    )?;
    for word in ["unchanged_since", "none_since"] {
        methods.set(
            word,
            lua.create_function(move |lua, (this, window): (Table, Value)| {
                let step = calls_step(lua, &this, word)?;
                step.set("window", window)?;
                Ok(step)
            })?,
        )?;
    }
    let meta = lua.create_table()?;
    meta.set("__index", methods)?;
    lua.create_function(move |lua, pattern: Option<String>| {
        let query = lua.create_table()?;
        query.set("pattern", pattern)?;
        query.set_metatable(Some(meta.clone()))?;
        Ok(query)
    })
}

fn calls_step(lua: &Lua, query: &Table, check: &str) -> mlua::Result<Table> {
    let step = lua.create_table()?;
    step.set("kind", "calls")?;
    step.set("pattern", query.get::<Option<String>>("pattern")?)?;
    step.set("check", check)?;
    Ok(step)
}

/// One assertion about text, closing over the kind of place it looks
/// in and whether the text has to be there.
fn holding(lua: &Lua, kind: &'static str, held: bool) -> mlua::Result<mlua::Function> {
    lua.create_function(move |lua, (this, needle): (Table, String)| {
        let step = lua.create_table()?;
        step.set("kind", kind)?;
        step.set("path", this.get::<String>("path")?)?;
        step.set("needle", needle)?;
        step.set("held", held)?;
        Ok(step)
    })
}

fn file_step(lua: &Lua, assertion: &Table, present: bool) -> mlua::Result<Table> {
    let step = lua.create_table()?;
    step.set("kind", "file")?;
    step.set("path", assertion.get::<String>("path")?)?;
    step.set("present", present)?;
    Ok(step)
}

fn read(header: &Table, id: &str) -> Result<Scenario, String> {
    only(
        header,
        &crate::dialect::names(crate::dialect::HEADER),
        "the scenario",
        id,
    )?;

    let name = text(header, "name", "the scenario", id)?;
    if name != id {
        return Err(broke(
            id,
            &format!("the scenario is named \"{name}\" but the file is {id}.luau"),
        ));
    }

    // A base state is a machine, and the machines are pinned in one
    // file. A scenario naming one nothing pins must hear so here,
    // rather than when a run goes looking for an image to clone.
    let base = text(header, "base", "the scenario", id)?;
    if let Some(refusal) = unpinned(&base) {
        return Err(broke(id, &refusal));
    }
    let worlds = only_of(header, id)?;

    let cites = cites(header, id)?;
    let needs = needs_of(header, id)?;
    let retires = retires_of(header, id)?;
    let residue = residue_of(header, id)?;
    let machines = machines_of(header, id)?;
    let (steps, on) = steps_of(header, &machines, id)?;
    // A calls query counts from a step, and the count of steps is not
    // known until they are all read. A window past the last step reads
    // an empty span and passes whatever it asserts, so it is bound here
    // where the whole scenario is in hand.
    let count = steps.len();
    for step in &steps {
        if let Step::Calls {
            check: Check::UnchangedSince(window) | Check::NoneSince(window),
            ..
        } = step
        {
            windowed(*window, count, "a calls window", id)?;
        }
    }
    let wounds = wounds_of(header, steps.len(), id)?;
    if let Some(refusal) = unstood(&machines, worlds, &wounds, &steps) {
        return Err(broke(id, refusal));
    }
    // A hung tool waits past every deadline the stub world allows, and
    // no further: a hang scenario proves niwa stops waiting at its own
    // clock, which is a claim only the stub world can hold. A real
    // machine's deadlines are longer than the wait, so the same
    // scenario there would never see the hang.
    if worlds.holds(crate::machine::World::Real)
        && wounds
            .iter()
            .any(|wound| matches!(wound.behavior, Behavior::Hang))
    {
        return Err(broke(
            id,
            "a hang behavior is the stub world's; the scenario needs only = \"stub\"",
        ));
    }
    Ok(Scenario {
        id: id.to_string(),
        base,
        worlds,
        wounds,
        cites,
        needs,
        knobs: knobs_of(header, id)?,
        retires,
        residue,
        machines,
        steps,
        on,
    })
}

/// Every step in order, and the machine each runs on, as its position
/// among the scenario's machines.
fn steps_of(
    header: &Table,
    machines: &[String],
    id: &str,
) -> Result<(Vec<Step>, Vec<usize>), String> {
    let listed: Table = header
        .get("steps")
        .map_err(|error| broke(id, &format!("the scenario has no steps: {error}")))?;
    // The steps are read as a list: a step under a key would never run.
    only_named(&listed, &[], "steps", id)?;
    let mut steps = Vec::new();
    let mut on = Vec::new();
    for step in listed.sequence_values::<Table>() {
        let step = step.map_err(|error| broke(id, &format!("a step is not a step: {error}")))?;
        let Some((place, held)) = placed(&step, machines, id)? else {
            // With two machines a bare step would have to guess which
            // one it runs on, so it is refused rather than given a
            // default. One machine is the only machine there is.
            if machines.len() > 1 {
                return Err(broke(
                    id,
                    &format!(
                        "step {} stands outside on, and the scenario declares {} machines; \
                         every step names the machine it runs on",
                        steps.len() + 1,
                        machines.len()
                    ),
                ));
            }
            steps.push(step_of(&step, id)?);
            on.push(0);
            continue;
        };
        for inner in held.sequence_values::<Table>() {
            let inner =
                inner.map_err(|error| broke(id, &format!("a step is not a step: {error}")))?;
            if placed(&inner, machines, id)?.is_some() {
                return Err(broke(
                    id,
                    &format!(
                        "step {} stands in an on inside another on; a step runs on one machine",
                        steps.len() + 1
                    ),
                ));
            }
            steps.push(step_of(&inner, id)?);
            on.push(place);
        }
    }
    Ok((steps, on))
}

/// `machines = { "alpha", "beta" }`: the stub machines this scenario
/// stands, each a whole machine with a root, a home, a ledger and a
/// journal of its own.
///
/// A name becomes the machine's directory, the host name its tools
/// answer with and the stem of the stamp niwa writes for it, so it is
/// lower-case letters, digits and dashes, starting with a letter. The
/// one name it may not be is the remotes directory the machines share.
fn machines_of(header: &Table, id: &str) -> Result<Vec<String>, String> {
    let Some(listed) = header
        .get::<Option<Table>>("machines")
        .map_err(|error| broke(id, &format!("machines: {error}")))?
    else {
        return Ok(Vec::new());
    };
    let names = words(&listed, "machines", id, |name| {
        let shaped = name.starts_with(|held: char| held.is_ascii_lowercase())
            && name
                .chars()
                .all(|held| held.is_ascii_lowercase() || held.is_ascii_digit() || held == '-');
        (!shaped || name == "remotes").then(|| {
            format!(
                "machines names \"{name}\", and a machine is named in lower-case letters, \
                 digits and dashes, starting with a letter, and never remotes"
            )
        })
    })?;
    if names.is_empty() {
        return Err(broke(
            id,
            "machines names no machine; leave it out for a scenario on one machine with no name",
        ));
    }
    if let Some(twice) = names
        .iter()
        .enumerate()
        .find_map(|(at, name)| names[..at].contains(name).then_some(name))
    {
        return Err(broke(id, &format!("machines names \"{twice}\" twice")));
    }
    Ok(names)
}

/// The machine an `on` step names, as its position among the
/// scenario's machines, and the steps it holds. A step that is no
/// `on` is nothing here.
fn placed(step: &Table, machines: &[String], id: &str) -> Result<Option<(usize, Table)>, String> {
    if text(step, "kind", "a step", id)? != "on" {
        return Ok(None);
    }
    let name = text(step, "machine", "an on step", id)?;
    if machines.is_empty() {
        return Err(broke(
            id,
            &format!("on \"{name}\" names a machine, and the scenario declares no machines"),
        ));
    }
    let place = machines
        .iter()
        .position(|held| *held == name)
        .ok_or_else(|| {
            broke(
                id,
                &format!(
                    "on \"{name}\" names no machine the scenario declares; it declares {}",
                    machines.join(", ")
                ),
            )
        })?;
    let held: Table = step
        .get("steps")
        .map_err(|error| broke(id, &format!("on \"{name}\": {error}")))?;
    // A step handed in place of the list is a table too, and reading
    // it as a list finds nothing in it. So is an empty list. Either
    // would load and run nothing on the machine it names. A step under
    // a key in the list is dropped by the same reading, so it is
    // refused too.
    if held.raw_len() == 0 {
        return Err(broke(
            id,
            &format!(
                "on \"{name}\" holds no list of steps; write on \"{name}\" {{ step, … }} with at \
                 least one step"
            ),
        ));
    }
    only_named(&held, &[], &format!("on \"{name}\""), id)?;
    Ok(Some((place, held)))
}

/// Why a scenario that declares machines cannot stand them, if it
/// cannot.
///
/// Each is cut because nothing needs it, and refused rather than
/// ignored: a real machine is one machine, a wound binds the tools of
/// one, and a killed run freezes one machine's calls by number. A
/// scenario that declares one name is held to the same rules, so the
/// rules do not change with the count.
fn unstood(
    machines: &[String],
    worlds: Worlds,
    wounds: &[Wound],
    steps: &[Step],
) -> Option<&'static str> {
    if machines.is_empty() {
        return None;
    }
    if worlds != Worlds::Stub {
        return Some(
            "machines stands stub machines, and the real world is one machine; \
             the scenario needs only = \"stub\"",
        );
    }
    if !wounds.is_empty() {
        return Some("a scenario that declares machines wounds none of them");
    }
    if steps
        .iter()
        .any(|step| matches!(step, Step::Run { options, .. } if options.kill.is_some()))
    {
        return Some("a scenario that declares machines kills no run");
    }
    None
}

/// `only = "real"`: the one world this scenario runs in, when it runs
/// in one.
///
/// A scenario that names none runs in both. Each world writes its own
/// ledger line for it, and the join between the two is what tells a
/// real machine diverging from a scenario that is broken outright. A
/// scenario that cannot answer in one of the worlds says which one,
/// and that is a claim about the scenario rather than a default.
fn only_of(header: &Table, id: &str) -> Result<Worlds, String> {
    let Some(named) = header
        .get::<Option<String>>("only")
        .map_err(|error| broke(id, &format!("only: {error}")))?
    else {
        return Ok(Worlds::Both);
    };
    match named.as_str() {
        "stub" => Ok(Worlds::Stub),
        "real" => Ok(Worlds::Real),
        otherwise => Err(broke(
            id,
            &format!(
                "only = \"{otherwise}\"; only names the stub world or the real one, and a \
                 scenario that runs in both names no world at all"
            ),
        )),
    }
}

/// Why this base state is no machine, if it is none.
///
/// `drills/images.luau` is the whole list. A file that will not read
/// is the refusal itself: a scenario cannot be held to a list nobody
/// could load.
fn unpinned(base: &str) -> Option<String> {
    let images = match crate::images::Images::load(Path::new(crate::REPO)) {
        Ok(images) => images,
        Err(refusal) => return Some(refusal),
    };
    if images.state(base).is_some() {
        return None;
    }
    let pinned: Vec<&str> = images
        .all()
        .iter()
        .map(|image| image.state.as_str())
        .collect();
    Some(format!(
        "base \"{base}\" is pinned by no image; {} pins {}",
        crate::images::FILE,
        pinned.join(", ")
    ))
}

/// `knobs = { NIWA_SCRIPT_CAP = "800ms" }`. Which names are legal is
/// `drills/contracts/knobs.luau`'s to say, and the runner asks it
/// before it builds the machine.
fn knobs_of(header: &Table, id: &str) -> Result<Vec<(String, String)>, String> {
    let Some(listed) = header
        .get::<Option<Table>>("knobs")
        .map_err(|error| broke(id, &format!("knobs: {error}")))?
    else {
        return Ok(Vec::new());
    };
    let mut knobs: Vec<(String, String)> = Vec::new();
    for pair in listed.pairs::<String, String>() {
        knobs.push(pair.map_err(|error| broke(id, &format!("knobs: {error}")))?);
    }
    knobs.sort();
    Ok(knobs)
}

/// `wounds = stub { brew = on_install { behavior.hold_lock(), during =
/// step(3) } }`. One tool, one behavior, one step.
fn wounds_of(header: &Table, steps: usize, id: &str) -> Result<Vec<Wound>, String> {
    let Some(held) = header
        .get::<Option<Table>>("wounds")
        .map_err(|error| broke(id, &format!("wounds: {error}")))?
    else {
        return Ok(Vec::new());
    };
    // Naming the stub world is what pins the wounds to it. A later
    // world is a different machine, and says so at the top of the
    // file. The name is read before the keys, so a file that forgot
    // it hears that rather than a complaint about a tool.
    if held.get::<Option<String>>("kind").ok().flatten().as_deref() != Some("stub") {
        return Err(broke(id, "the wounds are spelled `wounds = stub { … }`"));
    }
    only(&held, &["kind", "tools"], "the wounds", id)?;
    let stub: Table = held
        .get("tools")
        .map_err(|error| broke(id, &format!("wounds: {error}")))?;
    let mut wounds = Vec::new();
    for pair in stub.pairs::<String, Table>() {
        let (tool, held) = pair.map_err(|error| broke(id, &format!("wounds: {error}")))?;
        only_named(&held, &["verb", "during"], "a wound", id)?;
        let verb = held
            .get::<Option<String>>("verb")
            .map_err(|error| broke(id, &format!("wounds: {tool}: {error}")))?
            .ok_or_else(|| broke(id, &format!("wounds: {tool} is wounded through on_<verb>")))?;
        if held.raw_len() != 1 {
            return Err(broke(
                id,
                &format!(
                    "wounds: {tool} names {} behaviors, and takes one",
                    held.raw_len()
                ),
            ));
        }
        let behavior: Table = held
            .get(1)
            .map_err(|error| broke(id, &format!("wounds: {tool}: {error}")))?;
        wounds.push(Wound {
            tool,
            verb: Some(verb),
            behavior: behavior_of(&behavior, id)?,
            step: during_of(&held, steps, id)?,
        });
    }
    Ok(wounds)
}

fn behavior_of(held: &Table, id: &str) -> Result<Behavior, String> {
    let how = text(held, "how", "a behavior", id)?;
    match how.as_str() {
        "slow" => {
            let spelled = text(held, "duration", "a slow behavior", id)?;
            let ms = u64::try_from(duration_of(&spelled, id)?.as_millis())
                .map_err(|_| broke(id, &format!("the duration \"{spelled}\" is beyond a clock")))?;
            Ok(Behavior::Slow { ms })
        }
        "hold_lock" => Ok(Behavior::HoldLock),
        "garbage" => Ok(Behavior::Garbage),
        "deny" => Ok(Behavior::Deny),
        "hang" => Ok(Behavior::Hang),
        other => Err(broke(id, &format!("{other} is no behavior"))),
    }
}

/// A behavior covers one step. Without a window a wounded world never
/// heals, and a scenario that never heals proves nothing about
/// recovery, so `during` is not optional.
fn during_of(held: &Table, steps: usize, id: &str) -> Result<u32, String> {
    let during: Table = held
        .get("during")
        .map_err(|_| broke(id, "a world binding needs during = step(n)"))?;
    let kind = text(&during, "kind", "a window", id)?;
    if kind != "step" {
        return Err(broke(
            id,
            &format!("{kind} is no window; the window is step(n)"),
        ));
    }
    let number: u32 = during
        .get("number")
        .map_err(|error| broke(id, &format!("during: {error}")))?;
    windowed(number, steps, "during", id)
}

/// A step number a window names, refused when it is zero or past the
/// last step. A world binding's `during` and a calls query's window are
/// both held to it: a window that names no step of the scenario asserts
/// over an empty span, and an assertion that spans nothing is
/// vacuously true.
fn windowed(number: u32, steps: usize, whose: &str, id: &str) -> Result<u32, String> {
    let steps = u32::try_from(steps).unwrap_or(u32::MAX);
    if number == 0 || number > steps {
        return Err(broke(
            id,
            &format!("{whose} names step {number}, and the scenario stops at step {steps}"),
        ));
    }
    Ok(number)
}

/// The same refusal as `only`, for a table that carries a behavior in
/// its array part as well as named keys.
fn only_named(table: &Table, known: &[&str], whose: &str, id: &str) -> Result<(), String> {
    for pair in table.pairs::<Value, Value>() {
        let (key, _) = pair.map_err(|error| broke(id, &format!("{whose}: {error}")))?;
        if let Some(name) = key.as_string().map(mlua::LuaString::to_string_lossy)
            && !known.contains(&name.as_str())
        {
            return Err(broke(id, &format!("unknown key in {whose}: {name}")));
        }
    }
    Ok(())
}

/// Is this a claims matrix row?
///
/// A chapter row is `C07-02`: the chapter and the row inside it. A
/// cross-cutting row is `X-05`, and the matrix numbers those in one
/// sequence of their own.
pub fn names_a_row(id: &str) -> bool {
    let shape: Vec<char> = id.chars().collect();
    match shape.as_slice() {
        ['C', one, two, '-', three, four] => [one, two, three, four]
            .into_iter()
            .all(char::is_ascii_digit),
        ['X', '-', one, two] => [one, two].into_iter().all(char::is_ascii_digit),
        _ => false,
    }
}

/// Is this a shell drill's check? `14.1` is drill 14's first, and
/// `14.2b` is the one that drill wrote between its second and third.
pub fn names_a_check(id: &str) -> bool {
    let Some((drill, check)) = id.split_once('.') else {
        return false;
    };
    drill.len() == 2
        && drill.chars().all(|held| held.is_ascii_digit())
        && check.starts_with(|held: char| held.is_ascii_digit())
        && check
            .chars()
            .all(|held| held.is_ascii_digit() || held.is_ascii_lowercase())
}

/// Every string in one list a header carries, each held to the shape
/// its key takes.
///
/// `whose` names the key in a refusal, and `unshaped` answers a word
/// with the refusal it earns, or with nothing when the key takes it. A
/// key that takes any text refuses nothing.
fn words(
    listed: &Table,
    whose: &str,
    id: &str,
    unshaped: impl Fn(&str) -> Option<String>,
) -> Result<Vec<String>, String> {
    let mut held = Vec::new();
    for word in listed.sequence_values::<String>() {
        let word = word.map_err(|error| broke(id, &format!("{whose}: {error}")))?;
        if let Some(refusal) = unshaped(&word) {
            return Err(broke(id, &refusal));
        }
        held.push(word);
    }
    Ok(held)
}

/// `needs = { "dirty-ok", "macos-15" }`: what this scenario asks of
/// the machine it runs on.
///
/// The words are closed and a word nothing knows is refused. Absence
/// is not a default that might change: a scenario that names nothing
/// runs where every scenario has always run, and putting one on a
/// machine somebody else has lived on is a thing that is said out
/// loud.
fn needs_of(header: &Table, id: &str) -> Result<Vec<crate::matrix::Need>, String> {
    let Some(listed) = header
        .get::<Option<Table>>("needs")
        .map_err(|error| broke(id, &format!("needs: {error}")))?
    else {
        return Ok(Vec::new());
    };
    let spelled = words(&listed, "needs", id, |word| {
        crate::matrix::Need::read(word).is_none().then(|| {
            format!(
                "needs \"{word}\", and a scenario needs one of {}",
                crate::matrix::Need::WORDS.join(", ")
            )
        })
    })?;
    Ok(spelled
        .iter()
        .filter_map(|word| crate::matrix::Need::read(word))
        .collect())
}

fn cites(header: &Table, id: &str) -> Result<Vec<String>, String> {
    let listed: Table = header
        .get("cites")
        .map_err(|error| broke(id, &format!("the scenario cites nothing: {error}")))?;
    words(&listed, "cites", id, |cite| {
        (!names_a_row(cite))
            .then(|| format!("the cite \"{cite}\" is not shaped like C07-02 or X-05"))
    })
}

/// `retires = { "13.5", "13.6" }`: one check each, never a range. A
/// range would let a claim cover a check nobody read.
fn retires_of(header: &Table, id: &str) -> Result<Vec<String>, String> {
    let Some(listed) = header
        .get::<Option<Table>>("retires")
        .map_err(|error| broke(id, &format!("retires: {error}")))?
    else {
        return Ok(Vec::new());
    };
    words(&listed, "retires", id, |check| {
        (!names_a_check(check)).then(|| {
            format!("retires \"{check}\", and a check is one drill's one check, like 14.1")
        })
    })
}

/// `residue = { { check = "14.3", rows = { "C07-06" }, why = "…" } }`.
fn residue_of(header: &Table, id: &str) -> Result<Vec<Residue>, String> {
    let Some(listed) = header
        .get::<Option<Table>>("residue")
        .map_err(|error| broke(id, &format!("residue: {error}")))?
    else {
        return Ok(Vec::new());
    };
    let mut left = Vec::new();
    for held in listed.sequence_values::<Table>() {
        let held = held.map_err(|error| broke(id, &format!("residue: {error}")))?;
        only(
            &held,
            &crate::dialect::names(crate::dialect::RESIDUE),
            "a residue entry",
            id,
        )?;
        let check = text(&held, "check", "a residue entry", id)?;
        if !names_a_check(&check) {
            return Err(broke(
                id,
                &format!("residue names \"{check}\", and a check is one drill's one check"),
            ));
        }
        let listed: Table = held
            .get("rows")
            .map_err(|error| broke(id, &format!("residue {check}: rows: {error}")))?;
        let rows = words(&listed, &format!("residue {check}"), id, |row| {
            (!names_a_row(row))
                .then(|| format!("residue {check} names row \"{row}\", which is no matrix row"))
        })?;
        // A residue with no row is a check nothing cites, and a check
        // nothing cites is a check to retire or delete, not excuse.
        if rows.is_empty() {
            return Err(broke(
                id,
                &format!("residue {check} names no row, so nothing is waiting on it"),
            ));
        }
        left.push(Residue {
            check,
            rows,
            why: text(&held, "why", "a residue entry", id)?,
        });
    }
    Ok(left)
}

/// A boolean step field that must be spelled, read as `Option<bool>`
/// so a missing one is caught rather than read as `false`.
///
/// `held` and `present` each choose between an assertion and its
/// opposite: `false` reads `:lacks()` / `:absent()`. Deserialized as a
/// bare `bool`, a step table that never set the field would take the
/// `false` branch in silence and pass for the wrong reason. So the four
/// questions: the step asserts about a place, the field says which way
/// it must fall, none was found, and the fix is to write the assertion
/// through its dialect verb so the field is set.
fn flag(step: &Table, key: &str, whose: &str, id: &str) -> Result<bool, String> {
    match step.get::<Option<bool>>(key) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(broke(
            id,
            &format!(
                "{whose} sets no {key}, so which way it must fall is unsaid; \
                 write it through its dialect verb rather than let {key} default to false"
            ),
        )),
        Err(error) => Err(broke(id, &format!("{whose}: {key}: {error}"))),
    }
}

fn step_of(step: &Table, id: &str) -> Result<Step, String> {
    let kind = text(step, "kind", "a step", id)?;
    match kind.as_str() {
        "config" => Ok(Step::Config(text(step, "source", "a config step", id)?)),
        "fixture" => {
            let name = text(step, "name", "a fixture step", id)?;
            // The name is one directory under tests/fixtures, so it can
            // never reach above it.
            if name.is_empty()
                || !name
                    .chars()
                    .all(|held| held.is_ascii_lowercase() || held.is_ascii_digit() || held == '-')
            {
                return Err(broke(
                    id,
                    &format!(
                        "given.fixture \"{name}\" is no fixture name: lower-case letters, digits and dashes"
                    ),
                ));
            }
            Ok(Step::Fixture(name))
        }
        "sh" => Ok(Step::Sh(text(step, "command", "an sh step", id)?)),
        "text" => Ok(Step::Text {
            path: text(step, "path", "a text assertion", id)?,
            needle: text(step, "needle", "a text assertion", id)?,
            held: flag(step, "held", "a text assertion", id)?,
        }),
        "tree" => Ok(Step::Tree {
            path: text(step, "path", "a tree assertion", id)?,
            needle: text(step, "needle", "a tree assertion", id)?,
            held: flag(step, "held", "a tree assertion", id)?,
        }),
        "mode" => Ok(Step::Mode {
            path: text(step, "path", "a mode assertion", id)?,
            mode: text(step, "mode", "a mode assertion", id)?,
        }),
        "file" => Ok(Step::File {
            path: text(step, "path", "a file assertion", id)?,
            present: flag(step, "present", "a file assertion", id)?,
        }),
        "dir" => Ok(Step::Dir {
            path: text(step, "path", "a directory assertion", id)?,
        }),
        "run" => run_of(step, id),
        "install" => install_of(step, id),
        "calls" => calls_of(step, id),
        other => Err(broke(id, &format!("unknown step: {other}"))),
    }
}

/// `install { version = "0.1.2" }`.
///
/// Every key is optional, because the installer run with none of them
/// is the one a person runs from the line the site prints.
fn install_of(step: &Table, id: &str) -> Result<Step, String> {
    let options: Table = step
        .get("options")
        .map_err(|error| broke(id, &format!("an install step: {error}")))?;
    only(
        &options,
        &crate::dialect::names(crate::dialect::INSTALL_OPTIONS),
        "an install step",
        id,
    )?;
    let word = |key: &str| -> Result<Option<String>, String> {
        options
            .get::<Option<String>>(key)
            .map_err(|error| broke(id, &format!("an install step: {key}: {error}")))
    };
    Ok(Step::Install(Installing {
        version: word("version")?,
        base: word("base")?,
        args: needles(&options, "args", id)?,
        screen: screen_of(&options, id)?,
        exit: options
            .get::<Option<i32>>("exit")
            .map_err(|error| broke(id, &format!("an install step: exit: {error}")))?
            .unwrap_or(0),
        contains: needles(&options, "contains", id)?,
        lacks: needles(&options, "lacks", id)?,
    }))
}

/// One ledger query. Two of the four words carry the whole meaning of
/// the predicate, so each is bound to its one legitimate reading:
/// `unchanged_since` counts a pattern and needs one, `none_since` is
/// about every call and refuses one.
fn calls_of(step: &Table, id: &str) -> Result<Step, String> {
    let pattern = step
        .get::<Option<String>>("pattern")
        .map_err(|error| broke(id, &format!("a calls query: {error}")))?;
    let check = text(step, "check", "a calls query", id)?;
    let check = match check.as_str() {
        "count" => Check::Count(
            step.get::<usize>("times")
                .map_err(|error| broke(id, &format!("count: {error}")))?,
        ),
        "before" => Check::Before(text(step, "other", "before", id)?),
        "unchanged_since" => {
            if pattern.is_none() {
                return Err(broke(
                    id,
                    "unchanged_since counts one pattern; expect.calls needs one",
                ));
            }
            Check::UnchangedSince(window_of(step, id)?)
        }
        "none_since" => {
            if pattern.is_some() {
                return Err(broke(
                    id,
                    "none_since is about every call; expect.calls takes no pattern",
                ));
            }
            Check::NoneSince(window_of(step, id)?)
        }
        other => return Err(broke(id, &format!("{other} is no calls query"))),
    };
    Ok(Step::Calls { pattern, check })
}

/// `step(n)`, the same word a world binding's window is spelled with.
fn window_of(step: &Table, id: &str) -> Result<u32, String> {
    let window: Table = step
        .get("window")
        .map_err(|_| broke(id, "the query names the step it counts from: step(n)"))?;
    let kind = text(&window, "kind", "a window", id)?;
    if kind != "step" {
        return Err(broke(
            id,
            &format!("{kind} is no window; the window is step(n)"),
        ));
    }
    window
        .get("number")
        .map_err(|error| broke(id, &format!("the window: {error}")))
}

fn run_of(step: &Table, id: &str) -> Result<Step, String> {
    let command = command_of(&text(step, "command", "a run step", id)?, id)?;
    let options = match step.get::<Option<Table>>("options") {
        Ok(Some(options)) => options_of(&options, id)?,
        Ok(None) => RunOptions {
            exit: 0,
            deadline: None,
            snapshot: None,
            kill: None,
            screen: Screen::Terminal(Vec::new()),
            stdin: None,
            contains: Vec::new(),
            lacks: Vec::new(),
        },
        Err(error) => return Err(broke(id, &format!("a run step: {error}"))),
    };
    Ok(Step::Run { command, options })
}

/// The command is split on plain whitespace. A quote is refused
/// rather than half-honored, because a scenario that looks quoted and
/// is not would pass the wrong argument in silence.
fn command_of(command: &str, id: &str) -> Result<Vec<String>, String> {
    if command.contains('"') || command.contains('\'') {
        return Err(broke(
            id,
            &format!("the command `{command}` holds a quote, which this runner does not split"),
        ));
    }
    let words: Vec<String> = command
        .split_ascii_whitespace()
        .map(ToString::to_string)
        .collect();
    if words.first().map(String::as_str) != Some("niwa") {
        return Err(broke(
            id,
            &format!("the command `{command}` does not start with niwa"),
        ));
    }
    Ok(words)
}

fn options_of(options: &Table, id: &str) -> Result<RunOptions, String> {
    // A killed run never exits on its own, so nothing that measures
    // an ending measures it: not the exit code, not the screen, not
    // the turns it would have taken. `kill` stands alone.
    if let Some(kill) = kill_of(options, id)? {
        only(
            options,
            crate::dialect::RUN_KILL,
            "a run the scenario kills",
            id,
        )?;
        return Ok(RunOptions {
            exit: 0,
            deadline: None,
            snapshot: None,
            kill: Some(kill),
            screen: Screen::Terminal(Vec::new()),
            stdin: None,
            contains: Vec::new(),
            lacks: Vec::new(),
        });
    }
    only(options, crate::dialect::RUN, "a run step", id)?;
    let exit = options
        .get::<Option<i32>>("exit")
        .map_err(|error| broke(id, &format!("exit: {error}")))?
        .unwrap_or(0);
    let snapshot = options
        .get::<Option<String>>("snapshot")
        .map_err(|error| broke(id, &format!("snapshot: {error}")))?;
    // A snapshot name is written into a file path, so it holds only the
    // letters, digits and dashes a name is made of. A `/` or a `..` in
    // one would read and write a snapshot outside the directory the
    // suite keeps them in.
    if let Some(name) = &snapshot
        && (name.is_empty()
            || !name
                .chars()
                .all(|held| held.is_ascii_lowercase() || held.is_ascii_digit() || held == '-'))
    {
        return Err(broke(
            id,
            &format!("the snapshot name \"{name}\" is not lower-case letters, digits and dashes"),
        ));
    }
    let deadline = match options
        .get::<Option<String>>("deadline")
        .map_err(|error| broke(id, &format!("deadline: {error}")))?
    {
        Some(spelled) => Some(duration_of(&spelled, id)?),
        None => None,
    };
    let stdin = options
        .get::<Option<String>>("stdin")
        .map_err(|error| broke(id, &format!("stdin: {error}")))?;
    // A run reads a terminal or it reads what the scenario hands it,
    // never both: niwa asks whether stdin is a terminal before it
    // decides how to read a passphrase, so a run that named both would
    // prove one path while looking like the other. Handing it input is
    // what says which, and it says so on its own.
    let named = options
        .contains_key("tty")
        .map_err(|error| broke(id, &format!("tty: {error}")))?;
    let screen = match (stdin.is_some(), named) {
        (true, true) => {
            return Err(broke(
                id,
                "the run reads what the scenario hands it, so it has no terminal; take the tty out",
            ));
        }
        (true, false) => Screen::Piped,
        (false, _) => screen_of(options, id)?,
    };
    Ok(RunOptions {
        exit,
        deadline,
        snapshot,
        kill: None,
        screen,
        stdin,
        contains: needles(options, "contains", id)?,
        lacks: needles(options, "lacks", id)?,
    })
}

/// `kill = at.step(n)`: the run is killed after the nth call it makes
/// to a tool the machine inventories.
///
/// Zero is refused. A run killed before it asked the machine for
/// anything is a run that did nothing, and every verb has a way to do
/// nothing already.
fn kill_of(options: &Table, id: &str) -> Result<Option<u32>, String> {
    let Some(held) = options
        .get::<Option<Table>>("kill")
        .map_err(|error| broke(id, &format!("kill: {error}")))?
    else {
        return Ok(None);
    };
    let kind = text(&held, "kind", "a wound", id)?;
    if kind != "call" {
        return Err(broke(
            id,
            &format!("{kind} is no wound; a run is killed at at.step(n)"),
        ));
    }
    let number: u32 = held
        .get("number")
        .map_err(|error| broke(id, &format!("kill: {error}")))?;
    if number == 0 {
        return Err(broke(
            id,
            "kill = at.step(0) is a run that asked the machine for nothing",
        ));
    }
    Ok(Some(number))
}

/// `tty = { … }` names the turns; `tty = false` says the run has no
/// terminal at all. Saying `tty = true` is refused rather than
/// honored: it is what every other run does without saying so, and a
/// word that means nothing is a word a reader has to check.
fn screen_of(options: &Table, id: &str) -> Result<Screen, String> {
    match options
        .get::<Value>("tty")
        .map_err(|error| broke(id, &format!("tty: {error}")))?
    {
        Value::Nil => Ok(Screen::Terminal(Vec::new())),
        Value::Boolean(false) => Ok(Screen::Piped),
        Value::Boolean(true) => Err(broke(
            id,
            "tty = true is what a run does already; say nothing, or tty = false",
        )),
        Value::Table(turns) => {
            let mut taken = Vec::new();
            for turn in turns.sequence_values::<Table>() {
                let turn = turn.map_err(|error| broke(id, &format!("tty: {error}")))?;
                taken.push(turn_of(&turn, id)?);
            }
            Ok(Screen::Terminal(taken))
        }
        other => Err(broke(
            id,
            &format!(
                "tty holds {}, and it holds a list of turns or false",
                other.type_name()
            ),
        )),
    }
}

/// The text a run's screen must show, or must not.
fn needles(options: &Table, key: &str, id: &str) -> Result<Vec<String>, String> {
    let Some(listed) = options
        .get::<Option<Table>>(key)
        .map_err(|error| broke(id, &format!("{key}: {error}")))?
    else {
        return Ok(Vec::new());
    };
    words(&listed, key, id, |_| None)
}

fn turn_of(turn: &Table, id: &str) -> Result<Turn, String> {
    let kind = text(turn, "kind", "a tty turn", id)?;
    match kind.as_str() {
        "expect" => Ok(Turn::Expect(text(turn, "text", "a tty turn", id)?)),
        "send" => Ok(Turn::Send(text(turn, "keys", "a tty turn", id)?)),
        other => Err(broke(
            id,
            &format!("a tty list holds {other}, and holds only expect and send"),
        )),
    }
}

/// `30s` or `250ms`, and nothing else: a bare number leaves the unit
/// to whoever reads it next.
fn duration_of(spelled: &str, id: &str) -> Result<Duration, String> {
    let unmeasured = || {
        broke(
            id,
            &format!("the deadline \"{spelled}\" is not <n>s or <n>ms"),
        )
    };
    // A deadline is added to a clock, and a clock plus a duration near
    // the top of its range panics. No real deadline is longer than a
    // day, so one that is has miscounted, and it is refused here rather
    // than left to overflow the first `Instant` it reaches.
    let measured = |held: Duration| {
        if held > LONGEST {
            return Err(broke(
                id,
                &format!("the deadline \"{spelled}\" is longer than a day"),
            ));
        }
        Ok(held)
    };
    if let Some(number) = spelled.strip_suffix("ms") {
        return number
            .parse()
            .map(Duration::from_millis)
            .map_err(|_| unmeasured())
            .and_then(measured);
    }
    spelled
        .strip_suffix('s')
        .ok_or_else(unmeasured)?
        .parse()
        .map(Duration::from_secs)
        .map_err(|_| unmeasured())
        .and_then(measured)
}

/// Past any real deadline a drill names and far below where a clock
/// plus a duration overflows. The installer's own longest wait is an
/// hour; a day is past every deadline and short of a panic.
const LONGEST: Duration = Duration::from_hours(24);

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn header(body: &str) -> String {
        format!(
            "return scenario {{\n\
             \tname = \"walk\",\n\
             \tcites = {{ \"C07-02\" }},\n\
             \tbase = \"lived-in\",\n\
             {body}\n\
             }}\n"
        )
    }

    fn refusal(source: &str) -> String {
        evaluate(source, "walk").err().unwrap()
    }

    /// A scenario that says nothing about its machine needs what
    /// every scenario has always needed. The words are closed, so one
    /// nothing knows is a refusal and never a scenario sent somewhere
    /// nobody chose.
    #[test]
    fn what_a_scenario_needs_is_a_closed_list_and_absence_is_todays_machine() {
        let with = |needs: &str| {
            header(&format!(
                "\tneeds = {needs},\n\tsteps = {{ run \"niwa plan\" }},"
            ))
        };
        let held = evaluate(&with("{ \"dirty-ok\", \"macos-15\" }"), "walk").unwrap();
        assert_eq!(
            crate::matrix::labels(&held.needs),
            ["macos-15"],
            "a lived-in scenario goes to the runner it named"
        );
        let bare = evaluate(&header("\tsteps = { run \"niwa plan\" },"), "walk").unwrap();
        assert!(bare.needs.is_empty());
        let refused = refusal(&with("{ \"macos-14\" }"));
        assert!(refused.contains("needs \"macos-14\""), "{refused}");
        assert!(refused.contains("multi-machine"), "{refused}");
    }

    #[test]
    fn a_whole_scenario_reads_into_steps() {
        let source = header(
            "\tsteps = {\n\
             \t\tgiven.config [[niwa.file(\"~/.zshrc\")]],\n\
             \t\trun \"niwa apply\" {\n\
             \t\t\ttty = { expect \"apply 1 change?\", send \"y\" },\n\
             \t\t\tsnapshot = \"asks\",\n\
             \t\t\tdeadline = \"250ms\",\n\
             \t\t},\n\
             \t\texpect.file(\"~/.zshrc\"):exists(),\n\
             \t\texpect.file(\"~/.hushlogin\"):absent(),\n\
             \t},",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        assert_eq!(scenario.id, "walk");
        assert_eq!(scenario.steps.len(), 4);
        let Step::Run { command, options } = &scenario.steps[1] else {
            panic!("the second step is the run");
        };
        assert_eq!(command, &["niwa", "apply"]);
        assert_eq!(options.exit, 0);
        assert_eq!(options.deadline, Some(Duration::from_millis(250)));
        assert_eq!(options.snapshot.as_deref(), Some("asks"));
        let Screen::Terminal(turns) = &options.screen else {
            panic!("the run takes its turns on a terminal");
        };
        assert_eq!(turns.len(), 2);
        let Step::File { path, present } = &scenario.steps[3] else {
            panic!("the last step is a file assertion");
        };
        assert_eq!(path, "~/.hushlogin");
        assert!(!present);
    }

    /// A file step that never set `present` is refused, not read as
    /// `:absent()`. A bare `bool` would take the false branch in
    /// silence and pass the assertion for the wrong reason.
    #[test]
    fn a_file_step_missing_present_is_refused() {
        let source = header("\tsteps = { { kind = \"file\", path = \"~/x\" } },");
        let refused = refusal(&source);
        assert!(refused.contains("no present"), "{refused}");
    }

    /// The same floor under a text assertion: a step that never said
    /// which way `held` falls is refused, not read as `:lacks()`.
    #[test]
    fn a_text_step_missing_held_is_refused() {
        let source = header("\tsteps = { { kind = \"text\", path = \"~/x\", needle = \"y\" } },");
        let refused = refusal(&source);
        assert!(refused.contains("no held"), "{refused}");
    }

    /// A fixture is named by one directory under tests/fixtures, and a
    /// name that could reach above it is refused when the file is read.
    /// The tree it names is every file under that directory.
    #[test]
    fn a_fixture_step_names_one_directory_under_the_fixtures() {
        let source = header("\tsteps = { given.fixture \"example\" },");
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Fixture(name) = &scenario.steps[0] else {
            panic!("the step is a fixture");
        };
        assert_eq!(name, "example");
        let laid = fixture(name).unwrap();
        assert!(laid.iter().any(|(path, _)| path == Path::new("init.luau")));
        assert!(
            laid.iter()
                .any(|(path, _)| path == Path::new("modules/dev.luau"))
        );
        for name in ["../example", "", "Example"] {
            let source = header(&format!("\tsteps = {{ given.fixture \"{name}\" }},"));
            assert!(refusal(&source).contains("is no fixture name"), "{name}");
        }
    }

    /// The scenario's own hand on the machine, in the file and in the
    /// steps.
    #[test]
    fn an_sh_step_reads_into_its_command() {
        let source = header("\tsteps = { sh \"printf x >$HOME/.zshrc\" },");
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Sh(command) = &scenario.steps[0] else {
            panic!("the step is the hand");
        };
        assert_eq!(command, "printf x >$HOME/.zshrc");
    }

    /// Day one, as the file spells it: what the installer is told,
    /// and what it is watched on.
    #[test]
    fn an_install_step_reads_into_what_the_installer_is_told() {
        let source = header(
            "\tsteps = { install {\n\
             \t\tversion = \"0.1.2\",\n\
             \t\tbase = \"https://drills.invalid/release\",\n\
             \t} },",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Install(options) = &scenario.steps[0] else {
            panic!("the step is the installer");
        };
        assert_eq!(options.version.as_deref(), Some("0.1.2"));
        assert_eq!(
            options.base.as_deref(),
            Some("https://drills.invalid/release")
        );
        assert!(matches!(options.screen, Screen::Terminal(_)));
    }

    /// The installer a person runs is told nothing at all, and that is
    /// the run every key here is optional for.
    #[test]
    fn an_installer_told_nothing_is_a_whole_step() {
        let scenario = evaluate(&header("\tsteps = { install {} },"), "walk")
            .ok()
            .unwrap();
        let Step::Install(options) = &scenario.steps[0] else {
            panic!("the step is the installer");
        };
        assert!(options.version.is_none());
        assert!(options.base.is_none());
        assert!(options.args.is_empty());
        assert_eq!(options.exit, 0);
        assert!(options.contains.is_empty() && options.lacks.is_empty());
    }

    /// The words after `sh -s --`, the exit a refusal ends with, and
    /// what its screen shows, as the file spells them.
    #[test]
    fn an_install_step_reads_its_arguments_and_its_ending() {
        let source = header(
            "\tsteps = { install {\n\
             \t\targs = { \"--config\", \"~/seed\" },\n\
             \t\ttty = false,\n\
             \t\texit = 1,\n\
             \t\tcontains = { \"nothing was installed\" },\n\
             \t\tlacks = { \"is at\" },\n\
             \t} },",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Install(options) = &scenario.steps[0] else {
            panic!("the step is the installer");
        };
        assert_eq!(options.args, ["--config", "~/seed"]);
        assert!(matches!(options.screen, Screen::Piped));
        assert_eq!(options.exit, 1);
        assert_eq!(options.contains, ["nothing was installed"]);
        assert_eq!(options.lacks, ["is at"]);
    }

    /// It moves the machine, so it is no question a law may read
    /// between two marks.
    #[test]
    fn an_install_step_is_no_question() {
        let scenario = evaluate(&header("\tsteps = { install {} },"), "walk")
            .ok()
            .unwrap();
        assert!(!scenario.steps[0].asks());
    }

    #[test]
    fn an_unknown_install_key_names_itself() {
        let source = header("\tsteps = { install { verison = \"0.1.2\" } },");
        assert!(
            refusal(&source).contains("unknown key in an install step: verison"),
            "{}",
            refusal(&source)
        );
    }

    /// What a file holds is asked of the file, in the same two words
    /// a run asks of its screen.
    #[test]
    fn a_text_assertion_reads_into_a_path_and_a_needle() {
        let source = header(
            "\tsteps = {\n\
             \t\texpect.file(\"~/register\"):contains(\"omega\"),\n\
             \t\texpect.file(\"~/register\"):lacks(\"alpha\"),\n\
             \t},",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Text { path, needle, held } = &scenario.steps[0] else {
            panic!("the first step asks what the file holds");
        };
        assert_eq!(path, "~/register");
        assert_eq!(needle, "omega");
        assert!(held);
        let Step::Text { held, .. } = &scenario.steps[1] else {
            panic!("the second step asks what the file lacks");
        };
        assert!(!held);
    }

    /// A directory is asked for by its own word. `exists()` would
    /// take a plain file standing where the directory was declared.
    #[test]
    fn a_directory_assertion_reads_into_its_own_kind() {
        let source = header("\tsteps = { expect.file(\"~/.local/state/logs\"):dir() },");
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Dir { path } = &scenario.steps[0] else {
            panic!("the step asks for a directory");
        };
        assert_eq!(path, "~/.local/state/logs");
    }

    /// A screen no snapshot can hold is asked for the words that
    /// matter and held to the ones that must not be there.
    #[test]
    fn a_run_with_no_terminal_reads_into_pipes_and_needles() {
        let source = header(
            "\tsteps = { run \"niwa apply --yes\" {\n\
             \t\ttty = false,\n\
             \t\tcontains = { \" of 200 \" },\n\
             \t\tlacks = { \"\\27\" },\n\
             \t} },",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Run { options, .. } = &scenario.steps[0] else {
            panic!("the step is the run");
        };
        assert!(matches!(options.screen, Screen::Piped));
        assert_eq!(options.contains, [" of 200 "]);
        assert_eq!(options.lacks, ["\u{1b}"]);
    }

    /// A word that means what silence already means is a word a
    /// reader has to check.
    #[test]
    fn asking_for_the_terminal_every_run_has_is_refused() {
        let source = header("\tsteps = { run \"niwa check\" { tty = true } },");
        assert!(
            refusal(&source).contains("tty = true is what a run does already"),
            "{}",
            refusal(&source)
        );
    }

    /// A secret goes in on the run's own input, because an argument
    /// would put it in the process list. Handing a run input is what
    /// says it has no terminal.
    #[test]
    fn a_run_that_reads_its_input_takes_the_piped_path() {
        let source =
            header("\tsteps = { run \"niwa add secret github-token\" { stdin = [[hunter2]] } },");
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Run { options, .. } = &scenario.steps[0] else {
            panic!("the step is the run");
        };
        assert!(matches!(options.screen, Screen::Piped));
        assert_eq!(options.stdin.as_deref(), Some("hunter2"));
    }

    /// niwa asks whether its input is a terminal before it decides how
    /// to read a passphrase, so a run is one or the other.
    #[test]
    fn a_run_that_reads_its_input_may_not_name_a_terminal() {
        let source =
            header("\tsteps = { run \"niwa seal-key backup\" { stdin = [[x]], tty = false } },");
        assert!(
            refusal(&source).contains("so it has no terminal"),
            "{}",
            refusal(&source)
        );
    }

    /// An archive names its files by the digest of what is in them, so
    /// a scenario asks the tree rather than a path it cannot spell.
    #[test]
    fn a_tree_assertion_and_a_mode_read_into_their_steps() {
        let source = header(
            "\tsteps = {\n\
             \t\texpect.tree(\"~/.local/state/niwa/archive\"):lacks(\"hunter2\"),\n\
             \t\texpect.file(\"~/.netrc\"):mode(\"600\"),\n\
             \t},",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Tree { path, needle, held } = &scenario.steps[0] else {
            panic!("the first step asks what the tree holds");
        };
        assert_eq!(path, "~/.local/state/niwa/archive");
        assert_eq!(needle, "hunter2");
        assert!(!held);
        let Step::Mode { path, mode } = &scenario.steps[1] else {
            panic!("the second step asks what the file wears");
        };
        assert_eq!(path, "~/.netrc");
        assert_eq!(mode, "600");
    }

    #[test]
    fn a_header_knob_reads_into_a_name_and_a_value() {
        let source = header(
            "\tknobs = { NIWA_SCRIPT_CAP = \"800ms\" },\n\
             \tsteps = { run \"niwa check\" },",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        assert_eq!(
            scenario.knobs,
            [("NIWA_SCRIPT_CAP".to_string(), "800ms".to_string())]
        );
    }

    #[test]
    fn an_unknown_word_names_itself() {
        let source = header("\tsteps = { expct \"nothing\" },");
        assert!(
            refusal(&source).contains("unknown scenario word: expct"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_assignment_is_refused() {
        let source = format!("shortcut = run\n{}", header("\tsteps = {},"));
        assert!(
            refusal(&source).contains("never assigns: shortcut"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_word_cannot_be_rebound() {
        let source = format!("run = 5\n{}", header("\tsteps = {},"));
        assert!(
            refusal(&source).contains("never assigns: run"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_word_cannot_be_replaced_by_a_function() {
        let source = format!(
            "run = function(command) return {{ kind = \"config\", source = command }} end\n{}",
            header("\tsteps = {},")
        );
        assert!(
            refusal(&source).contains("never assigns: run"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_unknown_header_key_names_itself() {
        let source = header("\tsteps = {},\n\tflavor = \"salt\",");
        assert!(
            refusal(&source).contains("unknown key in the scenario: flavor"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn an_unknown_run_option_names_itself() {
        let source = header("\tsteps = { run \"niwa check\" { snapsot = \"x\" } },");
        assert!(
            refusal(&source).contains("unknown key in a run step: snapsot"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_quoted_command_is_refused() {
        let source = header("\tsteps = { run \"niwa apply --only \\\"shell\\\"\" },");
        assert!(
            refusal(&source).contains("holds a quote"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_command_that_is_not_niwa_is_refused() {
        let source = header("\tsteps = { run \"git status\" },");
        assert!(
            refusal(&source).contains("does not start with niwa"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_malformed_cite_names_itself() {
        let source = "return scenario {\n\
             \tname = \"walk\",\n\
             \tcites = { \"C7-2\" },\n\
             \tbase = \"lived-in\",\n\
             \tsteps = {},\n\
             }\n";
        assert!(
            refusal(source).contains("the cite \"C7-2\" is not shaped like C07-02 or X-05"),
            "{}",
            refusal(source)
        );
    }

    /// A scenario names the one world it runs in, or names none and
    /// runs in both. "both" is not a word: a scenario says it by
    /// saying nothing, so there is one spelling and not two.
    #[test]
    fn a_scenario_that_names_no_world_runs_in_both() {
        let source = "return scenario {\n\
             \tname = \"x\",\n\
             \tcites = {},\n\
             \tbase = \"lived-in\",\n\
             \tsteps = { run \"niwa plan\" {} },\n\
             }\n";
        let both = evaluate(source, "x").unwrap().worlds;
        assert!(both == Worlds::Both);
        assert!(both.holds(crate::machine::World::Stub));
        assert!(both.holds(crate::machine::World::Real));
        let named = source.replace(
            "base = \"lived-in\",",
            "base = \"lived-in\",\n\tonly = \"real\",",
        );
        let real = evaluate(&named, "x").unwrap().worlds;
        assert!(real == Worlds::Real);
        assert!(!real.holds(crate::machine::World::Stub));
        let otherwise = source.replace(
            "base = \"lived-in\",",
            "base = \"lived-in\",\n\tonly = \"both\",",
        );
        let refused = evaluate(&otherwise, "x").err().unwrap();
        assert!(
            refused.contains("a scenario that runs in both names no world at all"),
            "{refused}"
        );
    }

    #[test]
    fn another_base_state_is_refused() {
        let source = "return scenario {\n\
             \tname = \"walk\",\n\
             \tcites = { \"C07-02\" },\n\
             \tbase = \"pristine\",\n\
             \tsteps = {},\n\
             }\n";
        assert!(
            refusal(source).contains("base \"pristine\" is pinned by no image"),
            "{}",
            refusal(source)
        );
    }

    #[test]
    fn the_name_must_be_the_file_stem() {
        let source = header("\tsteps = {},");
        let refused = evaluate(&source, "the-walk").err().unwrap();
        assert!(
            refused.contains("named \"walk\" but the file is the-walk.luau"),
            "{refused}"
        );
    }

    /// A world is a table of tools, so the word that names which
    /// world it is has to be there to tell it from one.
    #[test]
    fn a_world_says_which_world_it_is() {
        let source = header(
            "\twounds = { brew = on_install { behavior.hold_lock(), during = step(1) } },\n\
             \tsteps = { run \"niwa check\" },",
        );
        assert!(
            refusal(&source).contains("the wounds are spelled `wounds = stub { \u{2026} }`"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_wound_reads_into_a_tool_a_verb_and_a_step() {
        let source = header(
            "\twounds = stub { brew = on_install { behavior.slow(\"250ms\"), during = step(1) } },\n\
             \tsteps = { run \"niwa check\" },",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        assert_eq!(scenario.wounds.len(), 1);
        assert_eq!(scenario.wounds[0].tool, "brew");
        assert_eq!(scenario.wounds[0].verb.as_deref(), Some("install"));
        assert_eq!(scenario.wounds[0].step, 1);
        assert!(matches!(
            scenario.wounds[0].behavior,
            Behavior::Slow { ms: 250 }
        ));
    }

    /// A world with no window never heals, and a scenario that never
    /// heals proves nothing about recovery.
    #[test]
    fn a_wound_needs_a_window() {
        let source = header(
            "\twounds = stub { brew = on_install { behavior.hold_lock() } },\n\
             \tsteps = { run \"niwa check\" },",
        );
        assert!(
            refusal(&source).contains("needs during = step(n)"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_window_names_a_step_the_scenario_reaches() {
        let source = header(
            "\twounds = stub { brew = on_install { behavior.hold_lock(), during = step(9) } },\n\
             \tsteps = { run \"niwa check\" },",
        );
        assert!(
            refusal(&source).contains("during names step 9, and the scenario stops at step 1"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_tool_is_wounded_through_a_verb() {
        let source = header(
            "\twounds = stub { brew = { behavior.hold_lock(), during = step(1) } },\n\
             \tsteps = { run \"niwa check\" },",
        );
        assert!(
            refusal(&source).contains("brew is wounded through on_<verb>"),
            "{}",
            refusal(&source)
        );
    }

    /// A calls query counts from a step, and a window past the last
    /// step reads an empty span and passes whatever it asserts.
    #[test]
    fn a_calls_window_names_a_step_the_scenario_reaches() {
        let source = header("\tsteps = { expect.calls():none_since(step(9999)) },");
        assert!(
            refusal(&source)
                .contains("a calls window names step 9999, and the scenario stops at step 1"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_ledger_query_reads_into_a_pattern_and_a_check() {
        let source = header(
            "\tsteps = {\n\
             \t\texpect.calls(\"brew install broken\"):count(1),\n\
             \t\texpect.calls():none_since(step(1)),\n\
             \t},",
        );
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Calls { pattern, check } = &scenario.steps[0] else {
            panic!("the first step is a query");
        };
        assert_eq!(pattern.as_deref(), Some("brew install broken"));
        assert!(matches!(check, Check::Count(1)));
        let Step::Calls { pattern, check } = &scenario.steps[1] else {
            panic!("the second step is a query");
        };
        assert!(pattern.is_none());
        assert!(matches!(check, Check::NoneSince(1)));
    }

    /// One predicate, two words, each bound to its one legitimate
    /// reading.
    #[test]
    fn unchanged_since_needs_the_pattern_it_counts() {
        let source = header("\tsteps = { expect.calls():unchanged_since(step(1)) },");
        assert!(
            refusal(&source).contains("unchanged_since counts one pattern"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn none_since_takes_no_pattern() {
        let source = header("\tsteps = { expect.calls(\"brew\"):none_since(step(1)) },");
        assert!(
            refusal(&source).contains("none_since is about every call"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_query_counts_from_a_window() {
        let source = header("\tsteps = { expect.calls():none_since(\"step 1\") },");
        assert!(
            refusal(&source).contains("the query names the step it counts from"),
            "{}",
            refusal(&source)
        );
    }

    /// The wound counts the run's own calls, which is why it is
    /// spelled with a word of its own.
    #[test]
    fn a_wound_reads_into_the_call_it_freezes() {
        let source = header("\tsteps = { run \"niwa apply --yes\" { kill = at.step(8) } },");
        let scenario = evaluate(&source, "walk").ok().unwrap();
        let Step::Run { options, .. } = &scenario.steps[0] else {
            panic!("the step is the run");
        };
        assert_eq!(options.kill, Some(8));
    }

    /// A killed run never ends on its own, so nothing that measures
    /// an ending stands beside the wound.
    #[test]
    fn a_killed_run_is_measured_by_nothing_else() {
        let source =
            header("\tsteps = { run \"niwa apply --yes\" { kill = at.step(8), exit = 1 } },");
        assert!(
            refusal(&source).contains("unknown key in a run the scenario kills: exit"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_run_killed_before_its_first_call_is_refused() {
        let source = header("\tsteps = { run \"niwa apply --yes\" { kill = at.step(0) } },");
        assert!(
            refusal(&source).contains("asked the machine for nothing"),
            "{}",
            refusal(&source)
        );
    }

    /// `step(n)` counts the scenario's steps and `at.step(n)` the
    /// run's calls, so the two windows are not interchangeable.
    #[test]
    fn a_wound_takes_the_window_that_counts_calls() {
        let source = header("\tsteps = { run \"niwa apply --yes\" { kill = step(8) } },");
        assert!(
            refusal(&source).contains("step is no wound; a run is killed at at.step(n)"),
            "{}",
            refusal(&source)
        );
    }

    #[test]
    fn a_deadline_needs_its_unit() {
        let source = header("\tsteps = { run \"niwa check\" { deadline = \"30\" } },");
        assert!(
            refusal(&source).contains("the deadline \"30\" is not <n>s or <n>ms"),
            "{}",
            refusal(&source)
        );
    }

    /// Each step runs on the machine its `on` names, and step numbers
    /// count across every `on`. One declared name needs no `on`: it
    /// is the only machine there is. `on` is a word of its own, and
    /// `on_install` still coins a window.
    #[test]
    fn a_step_runs_on_the_machine_its_on_names() {
        let two = header(
            "\tonly = \"stub\",\n\
             \tmachines = { \"alpha\", \"beta\" },\n\
             \tsteps = {\n\
             \t\ton \"alpha\" { run \"niwa plan\", run \"niwa apply --yes\" },\n\
             \t\ton \"beta\" { run \"niwa plan\" },\n\
             \t\ton \"alpha\" { run \"niwa check\" },\n\
             \t},",
        );
        let held = evaluate(&two, "walk").unwrap();
        assert_eq!(held.machines, ["alpha", "beta"]);
        assert_eq!(held.steps.len(), 4);
        assert_eq!(held.on, [0, 0, 1, 0]);
        let one = header(
            "\tonly = \"stub\",\n\
             \tmachines = { \"airborne\" },\n\
             \tsteps = { run \"niwa plan\", on \"airborne\" { run \"niwa check\" } },",
        );
        let held = evaluate(&one, "walk").unwrap();
        assert_eq!(held.on, [0, 0]);
        let bare = evaluate(&header("\tsteps = { run \"niwa plan\" },"), "walk").unwrap();
        assert!(bare.machines.is_empty());
        assert_eq!(bare.on, [0]);
        let window = header(
            "\twounds = stub { brew = on_install { behavior.hold_lock(), during = step(1) } },\n\
             \tsteps = { run \"niwa apply --yes\" },",
        );
        assert!(evaluate(&window, "walk").is_ok());
    }

    /// A scenario on two machines says where every step runs, names
    /// only the machines it declares, and stands them only where they
    /// can stand.
    #[test]
    fn machines_refuse_what_they_cannot_stand() {
        let on = |body: &str| {
            header(&format!(
                "\tonly = \"stub\",\n\tmachines = {{ \"alpha\", \"beta\" }},\n{body}"
            ))
        };
        let refused = [
            (
                on("\tsteps = { run \"niwa plan\" },"),
                "step 1 stands outside on, and the scenario declares 2 machines",
            ),
            (
                on("\tsteps = { on \"gamma\" { run \"niwa plan\" } },"),
                "on \"gamma\" names no machine the scenario declares; it declares alpha, beta",
            ),
            (
                on("\tsteps = { on \"alpha\" { on \"beta\" { run \"niwa plan\" } } },"),
                "step 1 stands in an on inside another on",
            ),
            (
                header("\tsteps = { on \"alpha\" { run \"niwa plan\" } },"),
                "on \"alpha\" names a machine, and the scenario declares no machines",
            ),
            (
                header(
                    "\tmachines = { \"alpha\" },\n\tsteps = { on \"alpha\" { run \"niwa plan\" } },",
                ),
                "machines stands stub machines, and the real world is one machine",
            ),
            (
                on(
                    "\twounds = stub { brew = on_install { behavior.hold_lock(), during = step(1) } },\n\
                    \tsteps = { on \"alpha\" { run \"niwa plan\" } },",
                ),
                "a scenario that declares machines wounds none of them",
            ),
            (
                on(
                    "\tsteps = { on \"alpha\" { run \"niwa apply --yes\" { kill = at.step(2) } } },",
                ),
                "a scenario that declares machines kills no run",
            ),
            (
                on(
                    "\tsteps = { on \"alpha\" (run \"niwa apply --yes\"), on \"beta\" { run \"niwa plan\" } },",
                ),
                "on \"alpha\" holds no list of steps",
            ),
            (
                on("\tsteps = { on \"alpha\" {}, on \"beta\" { run \"niwa plan\" } },"),
                "on \"alpha\" holds no list of steps",
            ),
            (
                on(
                    "\tsteps = { on \"alpha\" { run \"niwa plan\", x = sh [[exit 1]] }, \
                     on \"beta\" { run \"niwa plan\" } },",
                ),
                "unknown key in on \"alpha\": x",
            ),
            (
                on(
                    "\tsteps = { on \"alpha\" { run \"niwa plan\" }, x = on \"beta\" { run \"niwa plan\" } },",
                ),
                "unknown key in steps: x",
            ),
            (
                header("\tsteps = { run \"niwa plan\", x = sh [[exit 1]] },"),
                "unknown key in steps: x",
            ),
            (
                header("\tonly = \"stub\",\n\tmachines = { \"remotes\" },\n\tsteps = {},"),
                "machines names \"remotes\"",
            ),
            (
                header("\tonly = \"stub\",\n\tmachines = { \"1a\" },\n\tsteps = {},"),
                "starting with a letter",
            ),
            (
                header("\tonly = \"stub\",\n\tmachines = { \"Alpha\" },\n\tsteps = {},"),
                "machines names \"Alpha\"",
            ),
            (
                header("\tonly = \"stub\",\n\tmachines = { \"a\", \"a\" },\n\tsteps = {},"),
                "machines names \"a\" twice",
            ),
            (
                header("\tonly = \"stub\",\n\tmachines = {},\n\tsteps = {},"),
                "machines names no machine",
            ),
        ];
        for (source, said) in refused {
            let refusal = refusal(&source);
            assert!(refusal.contains(said), "{refusal}");
        }
    }
}
