//! `niwa.resource`: kinds the config defines itself.
//!
//! The kind's own Lua handlers do the work: `check` answers whether
//! the machine agrees, `apply` makes it agree, `describe` names the
//! resource in the kind's own words. Both handlers receive a handle
//! whose whole surface is `exec`; the handles share that shape at
//! this version, and the read/act split grows teeth when the acting
//! handle gains richer verbs. `reverse` is part of the contract: it
//! is validated here, and until undo can drive it, every custom
//! change is journaled irreversible by name.

use std::time::Duration;

use mlua::{Function, IntoLua as _, Lua, Table};

use crate::model::action::Action;
use crate::model::{Declaration, Identity, Kind, Value};

use super::spec::SpecCtx;
use super::{Ctx, freeze, provenance, result_table, settle, unit_of};

pub fn register(lua: &Lua, niwa: &Table, ctx: &Ctx) -> mlua::Result<()> {
    let resource_ctx = ctx.clone();
    niwa.set(
        "resource",
        lua.create_function(move |lua, (kind, def): (String, Table)| {
            define_kind(lua, &resource_ctx, &kind, &def)
        })?,
    )?;
    Ok(())
}

fn define_kind(lua: &Lua, ctx: &Ctx, kind: &str, def: &Table) -> mlua::Result<Function> {
    let prov = provenance(lua);
    let spec = SpecCtx {
        resource: "niwa.resource",
        provenance: &prov,
    };

    let valid = !kind.is_empty()
        && kind
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
        && !kind.starts_with('.')
        && !kind.ends_with('.');
    if !valid {
        return Err(spec.fail(&format!(
            "`{kind}` is not a kind name: use lowercase words joined by dots, like \"dotnet.tool\""
        )));
    }
    if Kind::RESERVED.contains(&kind) {
        return Err(spec.fail(&format!("`{kind}` is a built-in kind")));
    }

    spec.no_unknown_fields(
        def,
        &["check", "apply", "reverse", "describe", "privileged"],
    )?;
    let handlers = Handlers {
        check: handler(&spec, def, "check")?,
        apply: handler(&spec, def, "apply")?,
        describe: handler(&spec, def, "describe")?,
    };
    match def.get::<mlua::Value>("reverse")? {
        mlua::Value::Function(_) | mlua::Value::Boolean(false) => {}
        mlua::Value::Nil => {
            return Err(spec.fail(
                "`reverse` is part of the contract: give a function, or say `reverse = false` to mark the kind irreversible",
            ));
        }
        other => {
            return Err(spec.fail(&format!(
                "field `reverse` expects a function or `false`, got {}",
                other.type_name()
            )));
        }
    }
    let privileged = spec.opt_bool(def, "privileged")?.unwrap_or(false);

    if !ctx.state.borrow_mut().custom_kinds.insert(kind.to_string()) {
        return Err(spec.fail(&format!("kind `{kind}` is already defined")));
    }

    let declare_ctx = ctx.clone();
    let kind_name = kind.to_string();
    lua.create_function(move |lua, resource_spec: Table| {
        declare_custom(
            lua,
            &declare_ctx,
            &kind_name,
            &handlers,
            &resource_spec,
            privileged,
        )
    })
}

/// The three handlers every kind carries. `reverse` is validated at
/// definition and not held: nothing drives it yet.
struct Handlers {
    check: Function,
    apply: Function,
    describe: Function,
}

fn handler(spec: &SpecCtx<'_>, def: &Table, field: &str) -> mlua::Result<Function> {
    match def.get::<mlua::Value>(field)? {
        mlua::Value::Function(f) => Ok(f),
        mlua::Value::Nil => Err(spec.fail(&format!("field `{field}` is required"))),
        other => Err(spec.fail(&format!(
            "field `{field}` expects a function, got {}",
            other.type_name()
        ))),
    }
}

fn declare_custom(
    lua: &Lua,
    ctx: &Ctx,
    kind: &str,
    handlers: &Handlers,
    resource_spec: &Table,
    privileged: bool,
) -> mlua::Result<Table> {
    let prov = provenance(lua);
    let spec = SpecCtx {
        resource: kind,
        provenance: &prov,
    };
    let name = spec.required_str(resource_spec, "name")?;
    if name.is_empty() {
        return Err(spec.fail("field `name` cannot be empty"));
    }
    let canonical = spec.value("spec", &mlua::Value::Table(resource_spec.clone()))?;

    let declaration = Declaration {
        identity: Identity::new(Kind::Custom(kind.to_string()), name),
        spec: canonical,
        provenance: prov.clone(),
        unit: unit_of(&prov),
        privileged,
    };

    // No engine means the validation pass: record and stub, like
    // every other kind.
    let Some(engine) = ctx.engine.clone() else {
        return settle(lua, ctx, &declaration);
    };

    if let Some(truth) = engine
        .custom_gate(&declaration)
        .map_err(mlua::Error::external)?
    {
        ctx.record(declaration);
        return result_table(lua, ctx, &truth);
    }

    let described: String = handlers.describe.call(resource_spec.clone())?;
    // Both passes ask the kind's own check, through the read handle:
    // its reads are memoised like every query, so one run sees one
    // consistent world. The acting handle never caches — effects run.
    let in_sync: bool = handlers
        .check
        .call((read_handle(lua, ctx)?, resource_spec.clone()))?;

    let truth = if engine.is_planning() {
        let own = engine.custom_planned(&declaration, in_sync, &described);
        // A kind is defined once a run, so the winner's handlers are
        // these. Only its spec differs, and they read it as a table.
        engine
            .answer(&declaration, |winner| {
                let spec = table_of(lua, &winner.spec)?;
                let described: String = handlers.describe.call(spec.clone())?;
                let in_sync: bool = handlers.check.call((read_handle(lua, ctx)?, spec))?;
                Ok::<_, mlua::Error>(if in_sync {
                    Action::InSync
                } else {
                    Action::Change { detail: described }
                })
            })?
            .unwrap_or(own)
    } else {
        if !in_sync {
            handlers
                .apply
                .call::<()>((exec_handle(lua)?, resource_spec.clone()))?;
        }
        engine
            .custom_applied(&declaration, &described, !in_sync)
            .map_err(mlua::Error::external)?
    };
    ctx.record(declaration);
    result_table(lua, ctx, &truth)
}

/// The handle a kind's handlers receive. Its whole surface is
/// `exec`: run a command under the deadline, get `{ stdout, code }`
/// back. `code` is nil when the deadline killed the command.
/// The query handle a `check` receives: the same exec surface, with
/// every answer memoised per run keyed by the command line.
fn read_handle(lua: &Lua, ctx: &Ctx) -> mlua::Result<Table> {
    let handle = lua.create_table()?;
    let state = std::rc::Rc::clone(&ctx.state);
    handle.set(
        "exec",
        lua.create_function(move |lua, command: String| {
            if let Some((stdout, code)) = state.borrow().exec_cache.get(&command).cloned() {
                let result = lua.create_table()?;
                result.set("stdout", stdout)?;
                if let Some(code) = code {
                    result.set("code", code)?;
                }
                return Ok(result);
            }
            let finished = crate::util::proc::bounded_output(
                "/bin/sh",
                &["-c", &command],
                Duration::from_mins(10),
            )
            .ok_or_else(|| {
                mlua::Error::RuntimeError(format!(
                    "`{command}` did not start or ran past its deadline"
                ))
            })?;
            state
                .borrow_mut()
                .exec_cache
                .insert(command, (finished.stdout.clone(), finished.code));
            let result = lua.create_table()?;
            result.set("stdout", finished.stdout)?;
            if let Some(code) = finished.code {
                result.set("code", code)?;
            }
            Ok(result)
        })?,
    )?;
    freeze(lua, &handle)?;
    Ok(handle)
}

fn exec_handle(lua: &Lua) -> mlua::Result<Table> {
    let handle = lua.create_table()?;
    handle.set(
        "exec",
        lua.create_function(|lua, command: String| {
            let finished = crate::util::proc::bounded_output(
                "/bin/sh",
                &["-c", &command],
                Duration::from_mins(10),
            )
            .ok_or_else(|| {
                mlua::Error::RuntimeError(format!(
                    "`{command}` did not start or ran past its deadline"
                ))
            })?;
            let result = lua.create_table()?;
            result.set("stdout", finished.stdout)?;
            if let Some(code) = finished.code {
                result.set("code", code)?;
            }
            Ok(result)
        })?,
    )?;
    freeze(lua, &handle)?;
    Ok(handle)
}

/// A canonical spec as a table again, with the same fields. A spec
/// is made from a table, so its value is a map or a list.
fn table_of(lua: &Lua, value: &Value) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    match value {
        Value::List(items) => {
            for item in items {
                table.push(lua_of(lua, item)?)?;
            }
        }
        Value::Map(fields) => {
            for (key, field) in fields {
                table.set(key.as_str(), lua_of(lua, field)?)?;
            }
        }
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) => {}
    }
    Ok(table)
}

fn lua_of(lua: &Lua, value: &Value) -> mlua::Result<mlua::Value> {
    match value {
        Value::Bool(flag) => flag.into_lua(lua),
        Value::Int(number) => number.into_lua(lua),
        Value::Float(number) => number.into_lua(lua),
        Value::Str(text) => text.as_str().into_lua(lua),
        Value::List(_) | Value::Map(_) => table_of(lua, value).map(mlua::Value::Table),
    }
}
