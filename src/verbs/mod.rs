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
    let (state, loaded) = evaluate(paths, engine, facts, false)?;
    let declarations = state.declarations;
    let mut analysis = analyze(&declarations);
    analysis.results_read = state.results_read;
    analysis.loaded = loaded;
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

/// One run of the config's code: what it collected, and the chunks
/// that loaded. With `silent`, the config's own `print` says nothing.
fn evaluate(
    paths: &Paths,
    engine: Option<Rc<Engine>>,
    facts: &crate::facts::Facts,
    silent: bool,
) -> Result<(RunState, Vec<String>), Error> {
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
        if silent {
            lua.globals().set(
                "print",
                lua.create_function(|_, _: mlua::MultiValue| Ok(()))?,
            )?;
        }
        crate::api::build(lua, &ctx, facts)
    })?;
    runtime.run_entry()?;
    let loaded = runtime.loaded();
    let collected = std::mem::take(&mut *state.borrow_mut());
    Ok((collected, loaded))
}

/// The quiet pass before a plan pass: one run of the config as `check`
/// runs it, with no engine. It compares nothing, runs no command and
/// looks up no secret, and every result it reads says nothing changed.
/// It reads the plan pass's facts and prints nothing, so a person sees
/// one run. It hands on what each identity resolves to, because a
/// module's declaration is settled before the host file loads.
fn resolve(
    paths: &Paths,
    facts: &crate::facts::Facts,
) -> Result<crate::model::action::Resolution, Error> {
    let (state, _) = evaluate(paths, None, facts, true)?;
    Ok(analyze(&state.declarations).resolution())
}

/// The plan-pass prologue every reading verb shares: journal, the
/// quiet pass, a plan-mode engine, one run of the config, and the
/// display plan. `only` and `skip_privileged` are the scope the
/// execute pass will hold, when a plan precedes one.
pub fn plan_pass(
    out: &crate::out::Out,
    paths: &Paths,
    only: Option<&str>,
    skip_privileged: bool,
) -> Result<(crate::model::action::Plan, Analysis), Error> {
    let journal = crate::journal::Journal::load(&paths.state)?;
    let facts = crate::facts::Facts::gather(paths);
    let resolution = resolve(paths, &facts)?;
    let engine = Rc::new(Engine::new(
        crate::engine::Mode::Plan {
            only: only.map(ToString::to_string),
            skip_privileged,
        },
        resolution,
        paths.clone(),
        journal,
        out.clone(),
    )?);
    let analysis = run_pass(paths, Some(Rc::clone(&engine)), &facts)?;
    let plan = plan_of(engine, &analysis.overridden());
    Ok((plan, analysis))
}

/// Turn a finished plan pass into the display plan: one item per
/// identity, the last host declaration winning over modules, in
/// first-declared order. The items `overridden` names, by identity
/// and place, are kept aside with their verdicts for the execute
/// pass, which also learns each identity's winner from the items.
pub fn plan_of(
    engine: Rc<Engine>,
    overridden: &std::collections::HashSet<(String, String)>,
) -> crate::model::action::Plan {
    let (items, resolved) = Rc::try_unwrap(engine).map_or_else(
        |_| (Vec::new(), std::collections::HashSet::new()),
        Engine::into_parts,
    );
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
    let mut kept = Vec::new();
    let items: Vec<crate::model::action::Item> = order
        .into_iter()
        .filter_map(|identity| {
            let mut group = groups.remove(&identity)?;
            let index =
                crate::model::analysis::wins(group.iter().map(|item| &item.declaration.unit))?;
            let winner = group.swap_remove(index);
            kept.extend(group.into_iter().filter(|item| {
                overridden.contains(&(
                    item.declaration.identity.to_string(),
                    item.declaration.provenance.to_string(),
                ))
            }));
            Some(winner)
        })
        .collect();
    let winners = items
        .iter()
        .map(|item| (item.declaration.identity.clone(), item.declaration.clone()))
        .collect();
    crate::model::action::Plan {
        items,
        resolution: crate::model::action::Resolution {
            winners,
            overridden: resolved,
            kept,
        },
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
