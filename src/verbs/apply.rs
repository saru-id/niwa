//! `niwa apply`: one program, two passes. The plan pass predicts and
//! nothing more; after one confirmation the script runs again with
//! effects live, in program order, packages batching until a barrier.
//! Exit 0 on success, 1 on an error. `--yes` skips the confirmation
//! and refuses a dirty config tree unless `--dirty` says you truly
//! mean it. `--verify` re-checks everything after the run and names
//! anything not idempotent.

use std::io::IsTerminal as _;
use std::process::ExitCode;
use std::rc::Rc;

use crate::apply::Lock;
use crate::engine::{Engine, Mode};
use crate::error::Error;
use crate::journal::Journal;
use crate::model::action::Action;
use crate::out::{Mark, Out, count};
use crate::paths::Paths;

#[allow(
    clippy::struct_excessive_bools,
    reason = "these mirror independent command line flags"
)]
pub struct Options {
    pub yes: bool,
    pub dirty: bool,
    pub force: crate::model::action::ForceScope,
    pub verify: bool,
    pub interactive: bool,
    pub no_privileged: bool,
    pub only: Option<String>,
    pub sandbox: bool,
}

pub fn run(out: &Out, options: &Options) -> ExitCode {
    super::finish(out, apply(out, options))
}

fn apply(out: &Out, options: &Options) -> Result<ExitCode, Error> {
    let started = std::time::Instant::now();
    let paths = Paths::resolve()?;

    if options.sandbox {
        return sandbox_rehearsal(out, &paths);
    }

    // A tree mid-merge is nobody's config: refuse plainly, dirty
    // flag or not, until the person finishes or aborts the merge.
    super::refuse_mid_merge(&paths, "applying")?;

    // Unattended, a dirty tree means someone forgot to commit, and an
    // apply nobody watched would poison the stamp's honesty.
    if options.yes && !options.dirty && tree_is_dirty(&paths) {
        return Err(Error::DirtyTree);
    }

    let _lock = Lock::take(&paths.state)?;

    // Pass one: predict.
    let (mut intent, _) =
        super::plan_pass(out, &paths, options.only.as_deref(), options.no_privileged)?;

    // The winners come from the whole plan: a host winner outside
    // `--only` still holds another declaration of its key.
    let winners = intent.contested();
    scope_to_only(&mut intent, options.only.as_deref())?;

    let pending = intent.pending();
    if pending == 0 {
        let line = format!("{} · nothing to do", count(intent.items.len(), "resource"));
        out.result(Mark::Ok, &line);
        let mut journal = Journal::load(&paths.state)?;
        crate::apply::adopt(&intent.items, &paths, &mut journal);
        journal.save(&paths.state)?;
        close_run(out, &paths, intent.items.len());
        return Ok(ExitCode::SUCCESS);
    }

    super::plan::render_pending(out, &intent);

    checklist_up_front(out, &intent, pending);
    privileged_block(out, &intent);

    let Some(declined) = confirm(out, &paths, options, &intent, pending)? else {
        out.result(Mark::Ok, "canceled · nothing changed");
        return Ok(ExitCode::FAILURE);
    };
    if declined.len() >= pending {
        out.result(Mark::Ok, "everything passed over · nothing changed");
        return Ok(ExitCode::SUCCESS);
    }

    // Pass two: the same program, effects live.
    let mut journal = Journal::load(&paths.state)?;
    journal.set_context_commit(crate::stamp::config_commit(&paths).0);
    let engine = Rc::new(Engine::new(
        Mode::Execute {
            force: options.force.clone(),
            skip_privileged: options.no_privileged,
            only: options.only.clone(),
            declined,
            winners,
            overridden: std::mem::take(&mut intent.overridden),
            answered: std::mem::take(&mut intent.answered),
        },
        paths.clone(),
        journal,
        out.clone(),
    )?);
    let prefetches = arm_progress(&engine, &paths, &intent, pending);

    let run = super::run_pass(
        &paths,
        Some(Rc::clone(&engine)),
        &crate::facts::Facts::gather(&paths),
    )
    .and_then(|_| engine.finish());
    for handle in prefetches {
        let _ = handle.join();
    }
    if let Err(error) = run {
        engine.abort();
        let applied = engine.changed_count();
        out.error(&error);
        out.result(
            Mark::Failed,
            &format!(
                "{} applied · {} not reached · re-run to continue (done work is skipped)",
                count(applied, "change"),
                pending.saturating_sub(applied)
            ),
        );
        return Ok(ExitCode::FAILURE);
    }

    summarize(out, &paths, &engine, &intent, started.elapsed());

    close_run(out, &paths, intent.items.len());

    let skipped = engine.privileged_skipped();
    if !skipped.is_empty() {
        let predicate = if skipped.len() == 1 {
            "needs administrator rights and was left as it is"
        } else {
            "need administrator rights and were left as they are"
        };
        out.note(&format!("{} {predicate}", count(skipped.len(), "step")));
    }

    if options.verify {
        return Ok(verify(
            out,
            &paths,
            options.no_privileged,
            options.only.as_deref(),
        ));
    }
    Ok(ExitCode::SUCCESS)
}

/// The design's confirm phase: show the plan, ask once. `--yes`
/// skips the question; `--interactive` steps through the changes one
/// decision at a time instead. `None` means canceled.
fn confirm(
    out: &Out,
    paths: &Paths,
    options: &Options,
    intent: &crate::model::action::Plan,
    pending: usize,
) -> Result<Option<std::collections::HashSet<String>>, Error> {
    if options.yes {
        return Ok(Some(std::collections::HashSet::new()));
    }
    if !std::io::stdin().is_terminal() {
        return Err(Error::NeedsConfirmation);
    }
    if options.interactive {
        return Ok(walk(out, paths, intent));
    }
    if !out.confirm(&format!("apply {}? [y/N]", count(pending, "change"))) {
        return Ok(None);
    }
    Ok(Some(std::collections::HashSet::new()))
}

/// Interactive apply: every remaining difference, one decision at a
/// time. `d` shows the same diff `plan --diff` renders; `a` switches
/// to unattended once trust is established. `None` means canceled.
fn walk(
    out: &Out,
    paths: &Paths,
    intent: &crate::model::action::Plan,
) -> Option<std::collections::HashSet<String>> {
    let mut declined = std::collections::HashSet::new();
    let mut all = false;
    for item in &intent.items {
        if !matches!(item.action, Action::Create | Action::Change { .. }) {
            continue;
        }
        if all {
            continue;
        }
        loop {
            let answer = out.prompt(&format!(
                "{} · [y]es [s]kip [d]iff [a]ll [q]uit",
                item.declaration.identity
            ))?;
            match answer.as_str() {
                "y" | "" => break,
                "s" => {
                    declined.insert(item.declaration.identity.to_string());
                    break;
                }
                "d" => super::plan::render_item_diff(out, paths, item),
                "a" => {
                    all = true;
                    break;
                }
                "q" => return None,
                _ => {}
            }
        }
    }
    Some(declined)
}

/// The run's closing lines: what changed, what restarted, and what
/// stayed protected because a person's edits live there.
fn summarize(
    out: &Out,
    paths: &Paths,
    engine: &Engine,
    intent: &crate::model::action::Plan,
    elapsed: std::time::Duration,
) {
    use std::fmt::Write as _;
    let checked = intent.items.len() - intent.unchecked();
    let mut summary = format!("{checked} checked · {} changed", engine.changed_count());
    let failed = engine.failed_count();
    if failed > 0 {
        let _ = write!(summary, " · {failed} failed");
    }
    let protected = engine.protected();
    if !protected.is_empty() {
        let _ = write!(summary, " · {} protected", protected.len());
    }
    let _ = write!(summary, " · {:.1}s", elapsed.as_secs_f64());
    out.result(Mark::Ok, &summary);
    for target in engine.restarted() {
        out.result(Mark::Restarted, &format!("{target} restarted (once)"));
    }
    for identity in &protected {
        // The key is quoted because it is meant to be pasted: a bare
        // `~/.zshrc` reaches niwa as an absolute path, and force
        // compares the declared target, so an unquoted note would
        // name a target nothing declares.
        out.note(&format!(
            "{identity} holds edits niwa never wrote: pull them home, or apply --force '{}'",
            crate::model::Identity::parse(identity).key
        ));
        // The diff apply refused to guess about, shown instead.
        if let Some(item) = intent
            .items
            .iter()
            .find(|item| &item.declaration.identity.to_string() == identity)
        {
            super::plan::render_item_diff(out, paths, item);
        }
    }
}

/// Every apply's closing bookkeeping: the stamp, and the archive
/// horizon — time-based hygiene that runs whether or not anything
/// changed.
fn close_run(out: &Out, paths: &Paths, resources: usize) {
    stamp_and_warn(out, paths, resources);
    if let Ok(journal) = crate::journal::Journal::load(&paths.state) {
        crate::apply::prune_archives(paths, &journal);
    }
}

/// Write the stamp, and say so when this machine's id already stamps
/// under another name — renaming a Mac must never silently orphan its
/// host file.
fn stamp_and_warn(out: &Out, paths: &Paths, resources: usize) {
    let name = crate::facts::Facts::gather(paths).name;
    if name.is_empty() {
        return;
    }
    let this_machine = crate::stamp::machine_id(paths);
    for (stem, stamp) in crate::stamp::read_all(paths) {
        if stamp.machine_id == this_machine && stem != name {
            out.note(&format!(
                "this machine was \"{stem}\", now \"{name}\": rename hosts/{stem}.luau and state/{stem}.toml to match"
            ));
        }
    }
    if let Err(error) = crate::stamp::write(paths, &name, resources) {
        out.note(&format!("the stamp was not written: {error}"));
    }
}

/// `--sandbox`: does this config actually work from nothing? Files
/// and links land in a throwaway home; packages settle against an
/// empty prefix and are counted, never installed. The real machine
/// is not touched, which is the whole point.
fn sandbox_rehearsal(out: &Out, real: &Paths) -> Result<ExitCode, Error> {
    // An exclusively created scratch home: the rehearsal resolves
    // real secrets into it, so nobody else may own the directory.
    let scratch = crate::util::scratch_dir("niwa-sandbox")
        .map_err(|error| Error::apply("building the sandbox", error))?;
    let paths = real.sandboxed(&scratch);
    for dir in [&paths.home, &paths.state, &paths.brew_prefix, &paths.data] {
        std::fs::create_dir_all(dir)
            .map_err(|error| Error::apply("building the sandbox", error))?;
    }
    let verdict = rehearse(out, &paths);
    let _ = std::fs::remove_dir_all(&scratch);
    verdict
}

fn rehearse(out: &Out, paths: &Paths) -> Result<ExitCode, Error> {
    let (intent, _) = super::plan_pass(out, paths, None, false)?;

    let mut journal = Journal::load(&paths.state)?;
    let lock = crate::lockfile::Lockfile::load(paths)?;
    let mut files = 0usize;
    let mut packages = 0usize;
    let mut absolute = 0usize;
    for item in &intent.items {
        if !matches!(item.action, Action::Create | Action::Change { .. }) {
            continue;
        }
        match &item.declaration.identity.kind {
            crate::model::Kind::File | crate::model::Kind::Link => {
                // Only `~/` targets land in the sandbox home; an
                // absolute path would leave the rehearsal and touch
                // the real machine, which is the one forbidden thing.
                if !item.declaration.identity.key.starts_with("~/") {
                    absolute += 1;
                    continue;
                }
                crate::apply::perform(&item.declaration, paths, &mut journal, &lock, false)?;
                files += 1;
            }
            crate::model::Kind::BrewFormula
            | crate::model::Kind::BrewCask
            | crate::model::Kind::Npm
            | crate::model::Kind::Mise
            | crate::model::Kind::GithubRelease => packages += 1,
            _ => {}
        }
    }
    let mut summary = format!(
        "works from nothing · {} landed · {} would install",
        count(files, "file"),
        count(packages, "package")
    );
    if absolute > 0 {
        use std::fmt::Write as _;
        let _ = write!(
            summary,
            " · {} with absolute targets left untouched",
            count(absolute, "file")
        );
    }
    out.result(Mark::Ok, &summary);
    Ok(ExitCode::SUCCESS)
}

/// Arm the long-run progress line and start the background
/// downloads. Effects still land in program order: the install
/// re-verifies and downloads for itself when the cache is not ready.
fn arm_progress(
    engine: &Engine,
    paths: &Paths,
    intent: &crate::model::action::Plan,
    pending: usize,
) -> Vec<std::thread::JoinHandle<()>> {
    let open_checklist = intent.items.iter().filter(|item| is_manual(item)).count();
    // In CI the cadence honors NIWA_PROGRESS_EVERY seconds; thirty is
    // the design's one-plain-line-per-half-minute rule.
    let every = std::env::var("NIWA_PROGRESS_EVERY")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(30);
    engine.expect(pending, open_checklist, every);
    spawn_prefetches(paths, intent)
}

/// Every pending release download starts now, in the background;
/// each thread is bounded by its own network deadlines.
fn spawn_prefetches(
    paths: &Paths,
    intent: &crate::model::action::Plan,
) -> Vec<std::thread::JoinHandle<()>> {
    let Ok(lock) = crate::lockfile::Lockfile::load(paths) else {
        return Vec::new();
    };
    intent
        .items
        .iter()
        .filter(|item| {
            matches!(item.action, Action::Create | Action::Change { .. })
                && item.declaration.identity.kind == crate::model::Kind::GithubRelease
        })
        .filter_map(|item| {
            let repo = item.declaration.identity.key.clone();
            let pin = lock.github_release.get(&repo)?.clone();
            let paths = paths.clone();
            Some(std::thread::spawn(move || {
                crate::release::prefetch(&paths, &repo, &pin);
            }))
        })
        .collect()
}

/// `--only` scopes the run to one unit; a name nothing answers to is
/// a refusal, not a silent no-op. A unit whose every declaration a
/// host file overrides has no item, only overridden declarations, and
/// it still answers to its name.
fn scope_to_only(intent: &mut crate::model::action::Plan, only: Option<&str>) -> Result<(), Error> {
    let Some(only) = only else {
        return Ok(());
    };
    if !intent
        .items
        .iter()
        .chain(&intent.overridden)
        .any(|item| item.declaration.unit.is_named(only))
    {
        return Err(Error::Apply {
            doing: format!("applying --only {only}"),
            detail: "no module or host has that name".to_string(),
        });
    }
    intent
        .items
        .retain(|item| item.declaration.unit.is_named(only));
    Ok(())
}

/// The steps that need administrator rights, named with their
/// sources before anything asks for a password.
fn privileged_block(out: &Out, intent: &crate::model::action::Plan) {
    let privileged: Vec<&crate::model::action::Item> = intent
        .items
        .iter()
        .filter(|item| {
            matches!(item.action, Action::Create | Action::Change { .. })
                && item.declaration.privileged
        })
        .collect();
    if privileged.is_empty() {
        return;
    }
    out.plain("");
    let predicate = if privileged.len() == 1 {
        "needs administrator rights"
    } else {
        "need administrator rights"
    };
    out.result(
        Mark::Waiting,
        &format!("{} {predicate}", count(privileged.len(), "step")),
    );
    for item in privileged {
        out.note(&format!(
            "{} ({})",
            item.declaration.identity, item.declaration.provenance
        ));
    }
}

/// On a long run the human steps arrive up front, so hands can work
/// while the machine does: nothing in the checklist ever blocks the
/// apply.
fn checklist_up_front(out: &Out, intent: &crate::model::action::Plan, pending: usize) {
    let manual: Vec<&crate::model::action::Item> =
        intent.items.iter().filter(|item| is_manual(item)).collect();
    // Ten pending changes is where a run stops feeling instant; below
    // that the checklist would arrive after the summary anyway.
    if pending >= 10 && !manual.is_empty() {
        out.plain("");
        out.group("yours meanwhile");
        for item in manual {
            out.result(Mark::Waiting, &checklist_line(&item.declaration));
        }
    }
}

/// The System Settings anchors for the TCC panes the checklist can
/// name. An unknown pane simply gets no link — never a guessed one.
fn tcc_anchor(needs: &str) -> Option<&'static str> {
    match needs {
        "accessibility" => Some("Privacy_Accessibility"),
        "full-disk" | "full-disk-access" => Some("Privacy_AllFiles"),
        "screen-recording" => Some("Privacy_ScreenCapture"),
        "microphone" => Some("Privacy_Microphone"),
        "camera" => Some("Privacy_Camera"),
        "input-monitoring" => Some("Privacy_ListenEvent"),
        _ => None,
    }
}

/// A checklist item stays in a person's hands; the progress line and
/// the up-front listing both count the same set.
const fn is_manual(item: &crate::model::action::Item) -> bool {
    matches!(
        item.declaration.identity.kind,
        crate::model::Kind::Permission | crate::model::Kind::Manual
    )
}

/// A checklist row speaks its own deep link and pasteable command:
/// `open` is a door, `command` is shown, never executed.
fn checklist_line(declaration: &crate::model::Declaration) -> String {
    use std::fmt::Write as _;
    let mut line = declaration.identity.key.clone();
    if let crate::model::Value::Map(fields) = &declaration.spec {
        if let Some(crate::model::Value::Str(open)) = fields.get("open") {
            let _ = write!(line, " · open {open}");
        }
        if let Some(crate::model::Value::Str(command)) = fields.get("command") {
            let _ = write!(line, " · paste: {command}");
        }
        // A permission's pane has a deep link of its own: the door
        // opens on the exact System Settings screen when the pane is
        // one of the known TCC anchors.
        if let Some(crate::model::Value::Str(needs)) = fields.get("needs")
            && let Some(anchor) = tcc_anchor(needs)
        {
            let _ = write!(
                line,
                " · open x-apple.systempreferences:com.apple.preference.security?{anchor}"
            );
        }
    }
    line
}

/// The literal definition of idempotence: re-read everything, demand
/// silence, and name the resource and source line of anything that
/// still reports a change.
fn verify(out: &Out, paths: &Paths, ignore_privileged: bool, only: Option<&str>) -> ExitCode {
    let second = super::plan_pass(out, paths, only, ignore_privileged).map(|(plan, _)| plan);
    let second = match second {
        Ok(second) => second,
        Err(error) => {
            out.error(&error);
            return ExitCode::FAILURE;
        }
    };
    let unsettled: Vec<String> = second
        .items
        .iter()
        .filter(|item| matches!(item.action, Action::Create | Action::Change { .. }))
        .filter(|item| !(ignore_privileged && item.declaration.privileged))
        .filter(|item| only.is_none_or(|only| item.declaration.unit.is_named(only)))
        .map(|item| {
            format!(
                "{} ({})",
                item.declaration.identity, item.declaration.provenance
            )
        })
        .collect();
    if unsettled.is_empty() {
        out.result(Mark::Ok, "verified · a second pass changes nothing");
        return ExitCode::SUCCESS;
    }
    out.result(Mark::Failed, "not idempotent");
    for line in &unsettled {
        out.note(line);
    }
    ExitCode::FAILURE
}

/// Is the config repo's working tree dirty? A config that is not a
/// git repository has nothing to be dirty.
fn tree_is_dirty(paths: &Paths) -> bool {
    // The guard exists to refuse: a repo whose git will not answer
    // reads as dirty, never as clean.
    crate::stamp::tree_status(paths).is_none_or(|dirty| dirty)
}
