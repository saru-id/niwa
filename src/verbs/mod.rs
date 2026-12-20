//! One module per verb. Verbs orchestrate; the layers below them own
//! the behavior.

pub mod add;
pub mod apply;
pub mod check;
pub mod dashboard;
pub mod doctor;
pub mod explain;
pub mod export;
pub mod fmt;
pub mod history;
pub mod init;
pub mod machines;
pub mod migrate;
pub mod plan;
pub mod pull;
pub mod seal_key;
pub mod self_update;
pub mod tag;
pub mod undo;
pub mod uninstall;
pub mod update;

use std::cell::RefCell;
use std::rc::Rc;

use crate::api::{Ctx, RunState};
use crate::engine::Engine;
use crate::error::Error;
use crate::luau::{Limits, Runtime};
use crate::model::analysis::{Analysis, analyze};
use crate::model::{Kind, Value};
use crate::paths::Paths;

/// Every verb's closing move: render the error if there is one, and
/// turn the result into an exit code.
pub fn finish(
    out: &crate::out::Out,
    result: Result<std::process::ExitCode, Error>,
) -> std::process::ExitCode {
    result.unwrap_or_else(|error| {
        out.error(&error);
        std::process::ExitCode::FAILURE
    })
}

/// One pass over the config: run it, lint conflicts, and require
/// every `@self/` source to exist. Check passes no engine; plan and
/// apply pass one in the mode they mean. The caller gathers the facts
/// the config reads, so two passes can share one asking.
pub fn run_pass(
    paths: &Paths,
    engine: Option<Rc<Engine>>,
    facts: &crate::facts::Facts,
) -> Result<Analysis, Error> {
    run_config(paths, engine, facts, None)
}

/// What a plan pass's config printed, held until the pass is trusted.
type Printed = Rc<RefCell<Held>>;

/// The bytes a held `print` wrote, and whether they passed the cap.
#[derive(Default)]
struct Held {
    bytes: Vec<u8>,
    over: bool,
}

/// The most a plan pass holds of what its config prints: 1 MiB. A
/// config prints for a person, and 1 MiB is about 13,000 lines of 80
/// characters, more than a plan shows anyone. The held bytes live
/// outside the config's memory limit of 256 MiB, so the cap keeps them
/// small beside it. The text of each value is built by `tostring`
/// inside that limit before it reaches the hold, and the hold never
/// copies more than the cap. A pass that prints more is planned again
/// with no winners, and that pass prints as it goes.
const HELD_CAP: usize = 1 << 20;

impl Held {
    /// Keep `bytes`, or, when they would pass the cap, keep nothing
    /// more and let everything held go.
    fn keep(&mut self, bytes: &[u8]) {
        if self.over {
            return;
        }
        if self.bytes.len() + bytes.len() > HELD_CAP {
            self.over = true;
            self.bytes = Vec::new();
            return;
        }
        self.bytes.extend_from_slice(bytes);
    }
}

/// `run_pass`, with the config's `print` held in `printed` when given.
fn run_config(
    paths: &Paths,
    engine: Option<Rc<Engine>>,
    facts: &crate::facts::Facts,
    printed: Option<Printed>,
) -> Result<Analysis, Error> {
    if !paths.config.join("init.luau").is_file() {
        return Err(Error::ConfigMissing {
            dir: paths.config.clone(),
        });
    }
    let state = Rc::new(RefCell::new(RunState::default()));
    let ctx = Ctx {
        state: Rc::clone(&state),
        paths: paths.clone(),
        engine,
    };
    let limits = match &ctx.engine {
        Some(engine) if !engine.is_planning() => Limits::execute(),
        _ => Limits::default(),
    };
    let runtime = Runtime::new(paths, &limits, |lua| {
        if let Some(printed) = printed {
            hold(lua, printed)?;
        }
        crate::api::build(lua, &ctx, facts)
    })?;
    runtime.run_entry()?;

    let declarations = state.borrow().declarations.clone();
    let mut analysis = analyze(&declarations);
    analysis.results_read = state.borrow().results_read;
    analysis.loaded = runtime.loaded();
    if !analysis.conflicts.is_empty() {
        return Err(Error::Conflicts(analysis.conflicts));
    }

    let mut missing = Vec::new();
    for declaration in &declarations {
        let field = match declaration.identity.kind {
            Kind::File => "source",
            Kind::Link => "to",
            _ => continue,
        };
        let Value::Map(fields) = &declaration.spec else {
            continue;
        };
        let Some(Value::Str(source)) = fields.get(field) else {
            continue;
        };
        let resolved = source
            .strip_prefix("@self/")
            .map(|rest| paths.config.join(rest.trim_end_matches('/')));
        if !resolved.is_some_and(|path| path.exists()) {
            missing.push((source.clone(), declaration.provenance.clone()));
        }
    }
    if !missing.is_empty() {
        return Err(Error::MissingSources(missing));
    }

    let gate_hits = crate::gate::scan_repo(&paths.config);
    if !gate_hits.is_empty() {
        return Err(Error::Gate(
            gate_hits
                .into_iter()
                .map(|hit| (hit.file, hit.line, hit.reason))
                .collect(),
        ));
    }

    Ok(analysis)
}

/// The secrets a config asks for, from one quiet validation pass.
/// `None` when the config does not load; the caller reports that
/// through its own channel.
pub fn secrets_used(paths: &Paths) -> Option<Vec<(String, Option<String>)>> {
    let state = Rc::new(RefCell::new(RunState::default()));
    let ctx = Ctx {
        state: Rc::clone(&state),
        paths: paths.clone(),
        engine: None,
    };
    let facts = crate::facts::Facts::gather(paths);
    let runtime = Runtime::new(paths, &Limits::default(), |lua| {
        crate::api::build(lua, &ctx, &facts)
    })
    .ok()?;
    runtime.run_entry().ok()?;
    let used = state.borrow().secrets_used.clone();
    Some(used)
}

/// The host declaration that wins each identity another declaration
/// of that run declares with another spec, from a quiet run of the
/// config before a plan pass. A host declaration that overrides
/// nothing there is no winner, so a config whose host file overrides
/// nothing holds no output and plans once. It runs the config with no engine,
/// as `check` does, but skips `check`'s tests of `@self` sources and
/// of the gate. It compares nothing, runs no command, looks up no
/// secret, and every result it reads says nothing changed and that the
/// resource is present. It reads the plan pass's facts and prints
/// nothing. It has its own time limit, so a plan runs the config's
/// code twice. It cannot fail the run: when it raises an error or
/// finds a conflict it names no winner, and the plan pass reports what
/// is wrong. A declaration that depends on a result can make it name
/// a winner the plan pass does not declare, or miss one it does: a
/// module declaration only the passes that read results make is
/// missed.
/// `plan_pass` plans again when an early answer from a wrong winner
/// differs from what the plan's own winner gets. A declaration whose
/// winner it missed answers with its own verdict.
fn host_winners(
    paths: &Paths,
    facts: &crate::facts::Facts,
) -> std::collections::HashMap<crate::model::Identity, crate::model::Declaration> {
    let state = Rc::new(RefCell::new(RunState::default()));
    let ctx = Ctx {
        state: Rc::clone(&state),
        paths: paths.clone(),
        engine: None,
    };
    let ran = Runtime::new(paths, &Limits::default(), |lua| {
        silence(lua)?;
        crate::api::build(lua, &ctx, facts)
    })
    .and_then(|runtime| runtime.run_entry());
    let analysis = analyze(&state.borrow().declarations);
    if ran.is_err() || !analysis.conflicts.is_empty() {
        return std::collections::HashMap::new();
    }
    let overridden: std::collections::HashSet<String> = analysis
        .overridden()
        .into_iter()
        .map(|(identity, _)| identity)
        .collect();
    analysis
        .effective
        .into_iter()
        .filter(|declaration| {
            declaration.unit.is_host() && overridden.contains(&declaration.identity.to_string())
        })
        .map(|declaration| (declaration.identity.clone(), declaration))
        .collect()
}

/// A config's `print` that prints nothing.
fn silence(lua: &mlua::Lua) -> mlua::Result<()> {
    lua.globals().set(
        "print",
        lua.create_function(|_, _: mlua::MultiValue| Ok(()))?,
    )
}

/// A config's `print` that keeps in `printed` the bytes the built-in
/// `print` writes, in its order: each value becomes text through the
/// `tostring` the runtime ships, then a tab before every value but the
/// first, then a newline. A value whose text raises an error stops it
/// after the values before it, as it stops the built-in.
fn hold(lua: &mlua::Lua, printed: Printed) -> mlua::Result<()> {
    let tostring: mlua::Function = lua.globals().get("tostring")?;
    lua.globals().set(
        "print",
        lua.create_function(move |_, values: mlua::MultiValue| {
            for (index, value) in values.into_iter().enumerate() {
                let text: mlua::LuaString = tostring.call(value)?;
                let mut held = printed.borrow_mut();
                if index > 0 {
                    held.keep(b"\t");
                }
                held.keep(&text.as_bytes());
            }
            printed.borrow_mut().keep(b"\n");
            Ok(())
        })?,
    )
}

/// Print what a trusted plan pass held, line by line, through the
/// runtime's own `print`. That `print` writes to the C library's
/// standard output, whose buffer a pipe flushes when it fills and at
/// exit. niwa writes nothing to standard output during a plan pass,
/// so the lines land where they land when the config prints them
/// itself. A last line with no newline gains one.
fn replay(held: &Held) -> Result<(), Error> {
    let lua = mlua::Lua::new();
    let print: mlua::Function = lua.globals().get("print")?;
    let mut lines: Vec<&[u8]> = held.bytes.split(|byte| *byte == b'\n').collect();
    if lines.last().is_some_and(|last| last.is_empty()) {
        lines.pop();
    }
    for line in lines {
        print.call::<()>(lua.create_string(line)?)?;
    }
    Ok(())
}

/// The plan-pass prologue every reading verb shares: journal, the
/// quiet run, a plan-mode engine, one run of the config, and the
/// display plan. `only` and `skip_privileged` are what the execute
/// pass will hold, when a plan precedes one.
///
/// The rule: a plan pass's early answers stand only if the pass
/// finishes without an error, reaches every early answer it begins,
/// holds no more of what the config prints than `HELD_CAP`, and gives
/// each early answer exactly what the pass's own winner of that
/// identity gets, under the scope the execute pass holds. Otherwise
/// the pass is thrown away whole, and the config plans again with
/// less. An early answer that raised an error counts even when the
/// config caught the error, and an error in a pass that began an early
/// answer counts even when the answer raised it. After the first pass,
/// early answers that differ drop their winners. An error in a pass
/// that began an early answer, an early answer not reached, held
/// output past the cap, or a second difference drops every winner. A
/// pass with no winners answers nothing early and holds nothing: it is
/// the plan pass with no quiet run, and its outcome, success or error,
/// is final. So no run plans more than three times, and a pass that
/// began no early answer is final at once unless it printed past the
/// cap. Each pass has its own engine and its own run of the config, so
/// a discarded pass leaves nothing behind. A pass that may be thrown
/// away holds what the config prints, and only the kept pass's bytes
/// are printed. A discarded pass asks the machine again.
pub fn plan_pass(
    out: &crate::out::Out,
    paths: &Paths,
    only: Option<&str>,
    skip_privileged: bool,
) -> Result<(crate::model::action::Plan, Analysis), Error> {
    let facts = crate::facts::Facts::gather(paths);
    let mut winners = host_winners(paths, &facts);
    let mut first = true;
    loop {
        let printed = (!winners.is_empty()).then(Printed::default);
        let engine = Rc::new(Engine::new(
            crate::engine::Mode::Plan {
                winners: winners.clone(),
                only: only.map(ToString::to_string),
                skip_privileged,
            },
            paths.clone(),
            crate::journal::Journal::load(&paths.state)?,
            out.clone(),
        )?);
        let ran = run_config(paths, Some(Rc::clone(&engine)), &facts, printed.clone());
        let over = printed
            .as_ref()
            .is_some_and(|printed| printed.borrow().over);
        let outcome = match ran {
            _ if over || engine.early_failed() => {
                winners.clear();
                None
            }
            Err(_) if engine.answered_early() => {
                winners.clear();
                None
            }
            Err(error) => Some(Err(error)),
            Ok(analysis) => {
                let plan = plan_of(engine, &analysis.overridden());
                let wrong: std::collections::HashSet<_> = plan
                    .answered
                    .iter()
                    .filter(|answer| {
                        plan.items
                            .iter()
                            .find(|item| item.declaration.identity == answer.declaration.identity)
                            .is_none_or(|winner| {
                                crate::engine::truth_of(&answer.action)
                                    != crate::engine::scoped(only, skip_privileged, winner)
                            })
                    })
                    .map(|answer| answer.declaration.identity.clone())
                    .collect();
                if wrong.is_empty() {
                    Some(Ok((plan, analysis)))
                } else if first {
                    winners.retain(|identity, _| !wrong.contains(identity));
                    None
                } else {
                    winners.clear();
                    None
                }
            }
        };
        if let Some(outcome) = outcome {
            if let Some(printed) = printed {
                replay(&printed.borrow())?;
            }
            return outcome;
        }
        first = false;
    }
}

/// Turn a finished plan pass into the display plan: one item per
/// identity, the last host declaration winning over modules, in
/// first-declared order. The items `overridden` names, by identity
/// and place, are set aside with their verdicts for the execute pass,
/// and so are the plan pass's answers.
pub fn plan_of(
    engine: Rc<Engine>,
    overridden: &std::collections::HashSet<(String, String)>,
) -> crate::model::action::Plan {
    let (items, answered) =
        Rc::try_unwrap(engine).map_or_else(|_| (Vec::new(), Vec::new()), Engine::into_parts);
    let mut order: Vec<crate::model::Identity> = Vec::new();
    let mut groups: std::collections::HashMap<
        crate::model::Identity,
        Vec<crate::model::action::Item>,
    > = std::collections::HashMap::new();
    for item in items {
        let identity = item.declaration.identity.clone();
        if !groups.contains_key(&identity) {
            order.push(identity.clone());
        }
        groups.entry(identity).or_default().push(item);
    }
    // The model owns the precedence rule; this fold only applies it.
    let mut held = Vec::new();
    let items = order
        .into_iter()
        .filter_map(|identity| {
            let mut group = groups.remove(&identity)?;
            let index =
                crate::model::analysis::wins(group.iter().map(|item| &item.declaration.unit))?;
            let winner = group.swap_remove(index);
            held.extend(group.into_iter().filter(|item| {
                overridden.contains(&(
                    item.declaration.identity.to_string(),
                    item.declaration.provenance.to_string(),
                ))
            }));
            Some(winner)
        })
        .collect();
    crate::model::action::Plan {
        items,
        overridden: held,
        answered,
    }
}

/// The design's one git boundary: a mid-merge tree is nobody's
/// config, so nothing that writes to it (apply, pull, add) proceeds.
pub fn refuse_mid_merge(
    paths: &crate::paths::Paths,
    doing: &str,
) -> Result<(), crate::error::Error> {
    let dotgit = paths.config.join(".git");
    if !dotgit.exists() {
        return Ok(());
    }
    // In a plain checkout MERGE_HEAD sits under .git; a worktree's
    // .git is a file pointing elsewhere, so git itself answers where.
    let merging = if dotgit.is_dir() {
        dotgit.join("MERGE_HEAD").exists()
    } else {
        crate::util::proc::bounded_stdout(
            "git",
            &[
                "-C",
                &paths.config.display().to_string(),
                "rev-parse",
                "--git-path",
                "MERGE_HEAD",
            ],
            std::time::Duration::from_secs(10),
        )
        .is_some_and(|answer| {
            let head = std::path::Path::new(answer.trim());
            if head.is_absolute() {
                head.exists()
            } else {
                paths.config.join(head).exists()
            }
        })
    };
    if merging {
        return Err(crate::error::Error::apply(
            doing,
            "the config tree is mid-merge · finish or abort the merge first",
        ));
    }
    Ok(())
}
