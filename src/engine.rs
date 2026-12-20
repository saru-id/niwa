//! The engine behind a run: one program, two passes.
//!
//! In plan mode every declaration immediately reads actual state and
//! returns a predicted result, so guards and branches resolve the way
//! they will at execute time. In execute mode the script runs again
//! and effects land in program order — with one exception that is the
//! whole point of batching: consecutive declarations of the same
//! package kind coalesce into one installer invocation. Reading any
//! field of any pending result flushes the batch first, so `.changed`
//! is always the truth and never a guess.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use crate::apply::{Outcome, perform};
use crate::brew;
use crate::error::Error;
use crate::journal::Journal;
use crate::lockfile::Lockfile;
use crate::model::action::Action;
use crate::model::{Declaration, Identity, Kind};
use crate::paths::Paths;
use crate::plan::compare;

pub enum Mode {
    /// Read the machine, predict results, change nothing.
    Plan {
        /// The host declaration that wins each identity, as a quiet
        /// run of the config before this pass found it. A host file
        /// loads after the modules, so this pass meets a module's
        /// declaration before the host's.
        winners: HashMap<Identity, Declaration>,
        /// What the execute pass will hold: one unit by name, and
        /// privileged work.
        only: Option<String>,
        skip_privileged: bool,
    },
    /// Change the machine; `force` lifts the overwrite protection.
    Execute {
        force: crate::model::action::ForceScope,
        /// Skip everything that needs administrator rights: the
        /// design's answer for unattended and sandboxed runs.
        skip_privileged: bool,
        /// Act on one unit by name; everything else stands as it is.
        only: Option<String>,
        /// Identities the person passed over in the interactive
        /// walk; they stand as they are, this run.
        declined: std::collections::HashSet<String>,
        /// The plan's winner of each identity a host file wins or two
        /// declarations with different specs share, with its plan
        /// verdict, taken from the whole plan before `--only` scopes
        /// it. A declaration of such an identity whose spec in this
        /// pass differs from the plan winner's spec writes nothing,
        /// even one only this pass makes. A declaration with the plan
        /// winner's spec is no loser: it writes at its own place.
        winners: Vec<crate::model::action::Item>,
        /// Declarations a host file overrides, with the plan pass's
        /// verdict for each. The plan resolved their identities to the
        /// host's spec, so this pass leaves them as they stand. Each
        /// answers the config as the plan pass answered it, so a branch
        /// on its result goes the way it went in the plan. The list
        /// holds only what the plan pass declared. A declaration that
        /// only this pass makes is not in it: `winners` holds it when
        /// its identity has a winner and its spec differs.
        overridden: Vec<crate::model::action::Item>,
        /// Declarations the plan pass answered with the verdict of
        /// the host declaration that wins their identity, each with
        /// that verdict. Each answers this pass with it again, so the
        /// config takes the branches it took in the plan. Whether it
        /// writes is still the plan's fold. The answer is the plan's
        /// prediction of what the winner does, not what it then did.
        answered: Vec<crate::model::action::Item>,
    },
}

/// What a settled resource tells the config: the truth behind the
/// frozen result table.
#[derive(Clone, PartialEq, Eq)]
pub struct Truth {
    pub changed: bool,
    pub present: bool,
    pub failed: bool,
    pub version: Option<String>,
}

impl Truth {
    /// Nothing moved, the resource stands: the answer for work held
    /// outside a run's scope, and check mode's answer for everything.
    pub const UNCHANGED: Self = Self {
        changed: false,
        present: true,
        failed: false,
        version: None,
    };
}

/// One resource waiting in the package batch.
struct Pending {
    declaration: Declaration,
    optional: bool,
}

pub struct Engine {
    mode: Mode,
    paths: Paths,
    lock: Lockfile,
    journal: RefCell<Journal>,
    /// The open apply entry, in execute mode.
    apply_id: Option<u64>,
    batch: RefCell<Vec<Pending>>,
    truths: RefCell<HashMap<Identity, Truth>>,
    /// Planned actions by identity, in declaration order, for the
    /// plan verb's screen.
    items: RefCell<Vec<(Declaration, Action)>>,
    /// Plan mode: the declarations answered with the verdict of their
    /// identity's host winner, each with that verdict.
    answered: RefCell<Vec<(Declaration, Action)>>,
    /// Plan mode: whether the pass began an early answer. It is set
    /// before the winner's verdict is computed, so an error raised
    /// while computing it counts as an error in a pass that answered
    /// early.
    tried_early: std::cell::Cell<bool>,
    /// Plan mode: whether computing an early answer raised an error.
    /// The config can catch that error and go on, so the pass can end
    /// without one and still hold a branch the execute pass never
    /// takes.
    early_failed: std::cell::Cell<bool>,
    /// How many resources changed so far, for the failure screen's
    /// "applied · not reached" honesty.
    changed: RefCell<usize>,
    protected: RefCell<Vec<String>>,
    /// Restart targets queued by defaults writes, in first-write
    /// order; five writes to one domain restart its process once.
    restarts_pending: RefCell<Vec<String>>,
    /// Whether any preference file changed this run; the finish
    /// invalidates cfprefsd exactly once when one did.
    defaults_written: RefCell<bool>,
    restarted: RefCell<Vec<String>>,
    /// Privileged identities left untouched under --no-privileged.
    privileged_skipped: RefCell<Vec<String>>,
    /// Optional resources that failed, for the summary's honesty.
    failed: RefCell<usize>,
    /// Long-run progress, armed by `expect` on the execute pass.
    progress: RefCell<Option<Progress>>,
    /// The engine's own view of the terminal, for the progress line
    /// alone; every other word leaves through the verbs' `Out`.
    screen: crate::out::Out,
}

/// Position in the whole, for the design's long-run line: `12 of 47
/// · 6m · checklist: 2 items open`, with estimates wearing a `~`.
struct Progress {
    total: usize,
    open_checklist: usize,
    done: usize,
    started: std::time::Instant,
    last_emit: std::time::Instant,
    /// Piped runs emit one plain line this often (seconds).
    every: u64,
}

impl Engine {
    /// A lockfile that cannot be read is a refusal, never an empty
    /// default: an empty lock would quietly install whatever
    /// resolves today — the exact drift the lockfile exists to stop.
    pub fn new(
        mode: Mode,
        paths: Paths,
        mut journal: Journal,
        screen: crate::out::Out,
    ) -> Result<Self, Error> {
        let apply_id = match mode {
            Mode::Execute { .. } => Some(journal.begin_apply()),
            Mode::Plan { .. } => None,
        };
        let lock = Lockfile::load(&paths)?;
        Ok(Self {
            mode,
            paths,
            lock,
            journal: RefCell::new(journal),
            apply_id,
            batch: RefCell::new(Vec::new()),
            truths: RefCell::new(HashMap::new()),
            items: RefCell::new(Vec::new()),
            answered: RefCell::new(Vec::new()),
            tried_early: std::cell::Cell::new(false),
            early_failed: std::cell::Cell::new(false),
            changed: RefCell::new(0),
            protected: RefCell::new(Vec::new()),
            restarts_pending: RefCell::new(Vec::new()),
            defaults_written: RefCell::new(false),
            restarted: RefCell::new(Vec::new()),
            privileged_skipped: RefCell::new(Vec::new()),
            failed: RefCell::new(0),
            progress: RefCell::new(None),
            screen,
        })
    }

    /// Arm the long-run progress display: how much work the plan
    /// predicted, how many checklist items stay open, and how often
    /// a piped run emits its plain line. The verb layer owns the
    /// cadence; the engine is told, never asks the environment.
    pub fn expect(&self, total: usize, open_checklist: usize, every: u64) {
        *self.progress.borrow_mut() = Some(Progress {
            total,
            open_checklist,
            done: 0,
            started: std::time::Instant::now(),
            last_emit: std::time::Instant::now(),
            every,
        });
    }

    /// One more resource settled; redraw or emit the progress line.
    fn tick(&self, landed: usize) {
        use std::fmt::Write as _;
        let mut slot = self.progress.borrow_mut();
        let Some(progress) = slot.as_mut() else {
            return;
        };
        progress.done += landed;
        let elapsed = progress.started.elapsed().as_secs();
        let mut line = format!(
            "{} of {} · {}",
            progress.done.min(progress.total),
            progress.total,
            humanize(elapsed)
        );
        // An estimate from fewer than three settles, or five seconds,
        // is noise wearing a number; below that the line stays honest
        // and short.
        if progress.done >= 3 && progress.done < progress.total && elapsed >= 5 {
            let remaining =
                elapsed * (progress.total - progress.done) as u64 / progress.done as u64;
            let _ = write!(line, " · ~{} left", humanize(remaining.max(1)));
        }
        if progress.open_checklist > 0 {
            let _ = write!(line, " · checklist: {} items open", progress.open_checklist);
        }
        if self.screen.is_tty() {
            self.screen.progress_line(&line);
        } else if progress.last_emit.elapsed().as_secs() >= progress.every {
            progress.last_emit = std::time::Instant::now();
            self.screen.plain(&line);
        }
    }

    /// Settle one declaration: predict in plan mode, act (or enqueue)
    /// in execute mode. Returns the truth for the result table, or
    /// `None` when the answer is deferred behind the batch barrier.
    pub fn settle(&self, declaration: &Declaration) -> Result<Option<Truth>, Error> {
        match &self.mode {
            Mode::Plan { .. } => {
                let compared = |declaration: &Declaration| {
                    let journal = self.journal.borrow();
                    compare(declaration, &self.paths, &journal, &self.lock)
                };
                let action = compared(declaration);
                let truth = truth_of(&action);
                self.items.borrow_mut().push((declaration.clone(), action));
                let answer = self.answer(declaration, |winner| Ok::<_, Error>(compared(winner)))?;
                Ok(Some(answer.unwrap_or(truth)))
            }
            Mode::Execute { force, .. } => {
                if let Some(held) = self.gate(declaration) {
                    return Ok(Some(held));
                }
                if batchable(&declaration.identity.kind) {
                    // Coalescing is per provider: a different kind
                    // arriving cuts the batch first, so effects land
                    // in the config's own order across providers.
                    let cut = self.batch.borrow().last().is_some_and(|pending| {
                        pending.declaration.identity.kind != declaration.identity.kind
                    });
                    if cut {
                        self.flush()?;
                    }
                    self.batch.borrow_mut().push(Pending {
                        declaration: declaration.clone(),
                        optional: declaration.is_optional(),
                    });
                    return Ok(self.answered(declaration));
                }
                // Program order: anything else lands only after the
                // pending packages do.
                self.flush()?;
                let force = force.covers(&declaration.identity.key);
                let truth = self.perform_now(declaration, force)?;
                if truth.changed {
                    self.tick(1);
                }
                Ok(Some(self.answered(declaration).unwrap_or(truth)))
            }
        }
    }

    /// Plan mode: a declaration whose identity a host declaration wins
    /// with another spec answers with that winner's verdict, which
    /// `verdict` gives. That verdict changes nothing and lists no item.
    /// When the execute pass will hold the winner, the answer is that
    /// nothing moved. The execute pass answers the declaration with
    /// what this returns. `None` means the declaration answers with its
    /// own verdict.
    pub fn answer<E>(
        &self,
        declaration: &Declaration,
        verdict: impl FnOnce(&Declaration) -> Result<Action, E>,
    ) -> Result<Option<Truth>, E> {
        let Mode::Plan {
            winners,
            only,
            skip_privileged,
        } = &self.mode
        else {
            return Ok(None);
        };
        let Some(winner) = winners
            .get(&declaration.identity)
            .filter(|winner| winner.spec != declaration.spec)
        else {
            return Ok(None);
        };
        self.tried_early.set(true);
        let action = if held(only.as_deref(), *skip_privileged, winner) {
            Action::InSync
        } else {
            verdict(winner).inspect_err(|_| self.early_failed.set(true))?
        };
        let truth = truth_of(&action);
        self.answered
            .borrow_mut()
            .push((declaration.clone(), action));
        Ok(Some(truth))
    }

    /// Execute mode: what the plan pass answered this declaration with
    /// its winner's verdict. Declarations that share an identity and a
    /// place share a spec, or the conflict lint refused the run, so the
    /// first match is the answer they all had.
    fn answered(&self, declaration: &Declaration) -> Option<Truth> {
        let Mode::Execute { answered, .. } = &self.mode else {
            return None;
        };
        find(answered, declaration).map(|item| truth_of(&item.action))
    }

    /// Is this pass predicting rather than acting?
    pub const fn is_planning(&self) -> bool {
        matches!(self.mode, Mode::Plan { .. })
    }

    /// Does the journal already acknowledge this identity?
    pub fn is_acknowledged(&self, identity: &str) -> bool {
        self.journal.borrow().acknowledged(identity).is_some()
    }

    /// The lockfile's pin for a shared module, when one is recorded.
    pub fn module_pin(&self, key: &str) -> Option<crate::lockfile::UsePin> {
        self.lock.uses.get(key).cloned()
    }

    /// The lockfile's pin wins over the spec; the provider is told
    /// the version, never handed the lockfile.
    fn mise_request(&self, declaration: &Declaration) -> String {
        let pinned = self
            .lock
            .mise
            .get(&declaration.identity.key)
            .map(|pin| pin.version.as_str());
        crate::mise::request(declaration, pinned)
    }

    /// The truth for an identity whose result was deferred. Flushes
    /// the batch first: that is the barrier rule.
    pub fn resolve(&self, identity: &Identity) -> Result<Truth, Error> {
        self.flush()?;
        Ok(self
            .truths
            .borrow()
            .get(identity)
            .cloned()
            .unwrap_or(Truth {
                changed: false,
                present: false,
                failed: true,
                version: None,
            }))
    }

    /// A custom kind settles through its own Lua handlers: the API
    /// layer runs `check` and `apply` and reports back; the engine
    /// owns privilege, program order, the journal, and the plan
    /// screen. `None` means proceed to the handlers; a truth means
    /// the resource settled without running them.
    pub fn custom_gate(&self, declaration: &Declaration) -> Result<Option<Truth>, Error> {
        match &self.mode {
            Mode::Plan { .. } => Ok(None),
            Mode::Execute { .. } => {
                if let Some(held) = self.gate(declaration) {
                    return Ok(Some(held));
                }
                // Program order: pending packages land first.
                self.flush()?;
                Ok(None)
            }
        }
    }

    /// The gauntlet every executing resource passes. Declined in the
    /// walk, nothing moves and the result reads as the machine stands.
    /// Overridden by a host file, nothing moves and the result reads
    /// as the plan pass answered it. Under another module's `--only`,
    /// nothing moves, and the result reads as the machine stands unless
    /// the plan pass answered it with its winner's verdict. Privileged
    /// work under `--no-privileged` is counted and named, never
    /// attempted without rights, and reads the same way. `None` means
    /// proceed.
    fn gate(&self, declaration: &Declaration) -> Option<Truth> {
        let Mode::Execute {
            skip_privileged,
            only,
            declined,
            winners,
            overridden,
            ..
        } = &self.mode
        else {
            return None;
        };
        if declined.contains(&declaration.identity.to_string()) {
            return Some(Truth::UNCHANGED);
        }
        let answered = self.answered(declaration);
        // Declarations that share an identity and a place share a
        // spec, or the conflict lint refused the run. A built-in
        // kind's verdict depends on the spec and on state the plan
        // pass does not change, so for a built-in kind the first
        // match gives the verdict they all had. A custom kind whose
        // check keeps state can give two verdicts at one place, and
        // each declaration there answers with the first.
        if let Some(item) = find(overridden, declaration) {
            return Some(answered.unwrap_or_else(|| truth_of(&item.action)));
        }
        // Another declaration of a contested identity, with a spec that
        // differs from the plan winner's spec, whether or not the plan
        // pass made it: it writes nothing and answers with its plan
        // answer, or else with the verdict the plan gave the winner.
        // The winner matches by unit and place, not spec, because a
        // spec built from a result can differ between the passes and
        // the winner must still write. A declaration with the plan
        // winner's spec is no loser: it writes at its own place, and
        // that keeps the key written when this pass does not reach the
        // winner. When the winner's own spec differs between the
        // passes, such a declaration and the winner both write.
        if let Some(winner) = winners
            .iter()
            .find(|winner| winner.declaration.identity == declaration.identity)
            && (winner.declaration.unit != declaration.unit
                || winner.declaration.provenance != declaration.provenance)
            && winner.declaration.spec != declaration.spec
        {
            return Some(
                answered.unwrap_or_else(|| scoped(only.as_deref(), *skip_privileged, winner)),
            );
        }
        if only
            .as_deref()
            .is_some_and(|only| !declaration.unit.is_named(only))
        {
            return Some(answered.unwrap_or(Truth::UNCHANGED));
        }
        if *skip_privileged && declaration.privileged {
            self.privileged_skipped
                .borrow_mut()
                .push(declaration.identity.to_string());
            return Some(answered.unwrap_or(Truth::UNCHANGED));
        }
        None
    }

    /// Plan mode: the kind's own check verdict becomes the plan
    /// line, described in the kind's own words.
    pub fn custom_planned(
        &self,
        declaration: &Declaration,
        in_sync: bool,
        describe: &str,
    ) -> Truth {
        let action = if in_sync {
            Action::InSync
        } else {
            Action::Change {
                detail: describe.to_string(),
            }
        };
        let truth = truth_of(&action);
        self.items.borrow_mut().push((declaration.clone(), action));
        truth
    }

    /// Execute mode: record what the kind's apply did. The journal
    /// marks the change irreversible by name — driving the Lua
    /// `reverse` handler from undo lands after 0.1.0.
    pub fn custom_applied(
        &self,
        declaration: &Declaration,
        describe: &str,
        changed: bool,
    ) -> Result<Truth, Error> {
        if changed {
            let mut journal = self.journal.borrow_mut();
            if let Some(id) = self.apply_id {
                journal.record_step(
                    id,
                    crate::journal::Step {
                        identity: declaration.identity.to_string(),
                        effect: crate::journal::Effect::Irreversible {
                            what: describe.to_string(),
                        },
                    },
                );
            }
            journal.save(&self.paths.state)?;
            drop(journal);
            *self.changed.borrow_mut() += 1;
            self.tick(1);
        }
        Ok(self.answered(declaration).unwrap_or(Truth {
            changed,
            present: true,
            failed: false,
            version: None,
        }))
    }

    /// Run the pending package batch as one installer invocation per
    /// kind, then read the receipts back for the truth.
    pub fn flush(&self) -> Result<(), Error> {
        let pending = std::mem::take(&mut *self.batch.borrow_mut());
        if pending.is_empty() {
            return Ok(());
        }

        // What is already present costs nothing; only the missing
        // names go to the installer.
        let mut to_install: Vec<&Pending> = Vec::new();
        for entry in &pending {
            let installed = self.installed(&entry.declaration);
            if let Some(version) = installed {
                self.truths.borrow_mut().insert(
                    entry.declaration.identity.clone(),
                    Truth {
                        changed: false,
                        present: true,
                        failed: false,
                        version: Some(version),
                    },
                );
                acknowledge(&self.journal, &entry.declaration);
            } else {
                to_install.push(entry);
            }
        }

        for kind in [Kind::BrewFormula, Kind::BrewCask, Kind::Npm, Kind::Mise] {
            let group: Vec<&&Pending> = to_install
                .iter()
                .filter(|entry| entry.declaration.identity.kind == kind)
                .collect();
            if group.is_empty() {
                continue;
            }
            let invocation = match &kind {
                Kind::Npm => {
                    let names: Vec<String> = group
                        .iter()
                        .map(|entry| entry.declaration.identity.key.clone())
                        .collect();
                    crate::npm::install(&names, Duration::from_mins(30))
                }
                Kind::Mise => {
                    let requests: Vec<String> = group
                        .iter()
                        .map(|entry| self.mise_request(&entry.declaration))
                        .collect();
                    crate::mise::install(&requests, Duration::from_mins(30))
                }
                _ => {
                    let names: Vec<String> = group
                        .iter()
                        .map(|entry| entry.declaration.identity.key.clone())
                        .collect();
                    brew::install(&kind, &names, Duration::from_mins(30))
                }
            };

            for entry in &group {
                let version = self.installed(&entry.declaration);
                let landed = version.is_some();
                self.truths.borrow_mut().insert(
                    entry.declaration.identity.clone(),
                    Truth {
                        changed: landed,
                        present: landed,
                        failed: !landed,
                        version,
                    },
                );
                if landed {
                    *self.changed.borrow_mut() += 1;
                    self.tick(1);
                    acknowledge(&self.journal, &entry.declaration);
                    if let Some(id) = self.apply_id {
                        self.journal.borrow_mut().record_step(
                            id,
                            crate::journal::Step {
                                identity: entry.declaration.identity.to_string(),
                                effect: crate::journal::Effect::PackageInstalled,
                            },
                        );
                    }
                    self.journal.borrow().save(&self.paths.state)?;
                } else if entry.optional {
                    // The summary's honesty: a failed nice-to-have is
                    // still a failure, counted even though the run
                    // continues.
                    *self.failed.borrow_mut() += 1;
                } else {
                    // A failed resource throws by default, halting
                    // the run rather than cascading.
                    return Err(Error::ResourceFailed {
                        identity: entry.declaration.identity.to_string(),
                        provenance: entry.declaration.provenance.to_string(),
                        command: invocation.command.clone(),
                        code: invocation.code,
                        stderr: invocation.stderr_tail,
                    });
                }
            }
        }
        Ok(())
    }

    /// Is a batchable declaration already satisfied? Returns a
    /// version-ish string when it is; npm has no cheap version, so
    /// presence answers with an empty marker.
    fn installed(&self, declaration: &Declaration) -> Option<String> {
        match &declaration.identity.kind {
            Kind::Npm => crate::npm::installed(&declaration.identity.key).then(String::new),
            Kind::Mise => crate::mise::installed(
                &self.paths,
                &declaration.identity.key,
                self.lock
                    .mise
                    .get(&declaration.identity.key)
                    .map(|pin| pin.version.as_str()),
            ),
            _ => brew::installed(
                &self.paths,
                &declaration.identity.kind,
                &declaration.identity.key,
            ),
        }
    }

    fn perform_now(&self, declaration: &Declaration, force: bool) -> Result<Truth, Error> {
        let mut journal = self.journal.borrow_mut();
        let (outcome, effect) = perform(declaration, &self.paths, &mut journal, &self.lock, force)?;
        if let (Some(id), Some(effect)) = (self.apply_id, effect) {
            journal.record_step(
                id,
                crate::journal::Step {
                    identity: declaration.identity.to_string(),
                    effect,
                },
            );
        }
        journal.save(&self.paths.state)?;
        drop(journal);
        match outcome {
            Outcome::Done => {
                *self.changed.borrow_mut() += 1;
                if matches!(declaration.identity.kind, Kind::Defaults) {
                    *self.defaults_written.borrow_mut() = true;
                }
                self.queue_restart(declaration);
            }
            Outcome::Protected => self
                .protected
                .borrow_mut()
                .push(declaration.identity.to_string()),
            Outcome::InSync | Outcome::Unchecked => {}
            Outcome::Failed => *self.failed.borrow_mut() += 1,
        }
        Ok(match outcome {
            Outcome::Done => Truth {
                changed: true,
                present: true,
                failed: false,
                version: None,
            },
            Outcome::InSync | Outcome::Protected | Outcome::Unchecked => Truth::UNCHANGED,
            Outcome::Failed => Truth {
                changed: false,
                present: false,
                failed: true,
                version: None,
            },
        })
    }

    /// Whether this plan pass began to answer any declaration with the
    /// verdict of the winner of its identity, whether or not the answer
    /// was reached.
    pub const fn answered_early(&self) -> bool {
        self.tried_early.get()
    }

    /// Whether this plan pass began an early answer it did not reach,
    /// whether or not the config caught the error.
    pub const fn early_failed(&self) -> bool {
        self.early_failed.get()
    }

    /// The plan pass's items, in declaration order, and the
    /// declarations it answered with their winner's verdict.
    pub fn into_parts(
        self,
    ) -> (
        Vec<crate::model::action::Item>,
        Vec<crate::model::action::Item>,
    ) {
        let items = |list: RefCell<Vec<(Declaration, Action)>>| {
            list.into_inner()
                .into_iter()
                .map(|(declaration, action)| crate::model::action::Item {
                    declaration,
                    action,
                })
                .collect()
        };
        (items(self.items), items(self.answered))
    }

    /// Close an execute pass: run whatever the batch still holds,
    /// restart what the defaults writes asked for (once per process),
    /// drop an apply entry that changed nothing, save.
    pub fn finish(&self) -> Result<(), Error> {
        self.flush()?;
        self.screen.progress_clear();
        self.settle_restarts();
        if let Some(id) = self.apply_id {
            self.journal.borrow_mut().discard_empty_apply(id);
        }
        self.journal.borrow().save(&self.paths.state)
    }

    /// The restart debt of this run's preference writes, paid on the
    /// way out — on failure too, or a landed write would sit invisible
    /// behind cfprefsd's cache with no later run to flush it.
    fn settle_restarts(&self) {
        // cfprefsd caches preference domains; a plist written behind
        // its back can be ignored or reverted from the cache. One
        // invalidation per run makes the writes real, before any app
        // restarts and re-reads them.
        if *self.defaults_written.borrow() {
            let _ = crate::util::proc::bounded_output(
                "killall",
                &["cfprefsd"],
                Duration::from_secs(10),
            );
        }
        for target in self.restarts_pending.borrow_mut().drain(..) {
            let killed = crate::util::proc::bounded_output(
                "killall",
                &[target.as_str()],
                Duration::from_secs(10),
            )
            .is_some_and(|finished| finished.code == Some(0));
            if killed {
                self.restarted.borrow_mut().push(target);
            }
        }
    }

    /// A defaults write asks for its process restart; the queue keeps
    /// one entry per target, so five writes bounce the Dock once.
    fn queue_restart(&self, declaration: &Declaration) {
        let Some(target) = crate::defaults::restart_target(declaration) else {
            return;
        };
        // killall receives this as its one argument: a process name,
        // never an option or a path.
        let clean = !target.is_empty()
            && !target.starts_with('-')
            && target
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' || c == ' ');
        if !clean {
            return;
        }
        let mut pending = self.restarts_pending.borrow_mut();
        if !pending.contains(&target) {
            pending.push(target);
        }
    }

    /// Optional resources that failed this run.
    pub fn failed_count(&self) -> usize {
        *self.failed.borrow()
    }

    /// The processes this run actually bounced, in order.
    pub fn restarted(&self) -> Vec<String> {
        self.restarted.borrow().clone()
    }

    /// What --no-privileged left for a privileged run.
    pub fn privileged_skipped(&self) -> Vec<String> {
        self.privileged_skipped.borrow().clone()
    }

    /// Close a failed execute pass: keep what landed for undo, but
    /// never keep an empty entry.
    pub fn abort(&self) {
        // The failure report is the next thing a person reads, and
        // the progress line is still on that row. Taking it off here
        // is what keeps the count from running into the first word
        // of the report.
        self.screen.progress_clear();
        self.settle_restarts();
        if let Some(id) = self.apply_id {
            self.journal.borrow_mut().discard_empty_apply(id);
        }
        let _ = self.journal.borrow().save(&self.paths.state);
    }

    pub fn changed_count(&self) -> usize {
        *self.changed.borrow()
    }

    pub fn protected(&self) -> Vec<String> {
        self.protected.borrow().clone()
    }
}

const fn batchable(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::BrewFormula | Kind::BrewCask | Kind::Npm | Kind::Mise
    )
}

fn acknowledge(journal: &RefCell<Journal>, declaration: &Declaration) {
    journal.borrow_mut().acknowledge(
        declaration.identity.to_string(),
        crate::journal::Acknowledgement::new(declaration.spec.clone(), None),
    );
}

/// Elapsed time in the voice rules' shape: seconds young, minutes
/// soon, hours eventually.
fn humanize(seconds: u64) -> String {
    match seconds {
        0..=89 => format!("{seconds}s"),
        90..=5_399 => format!("{}m", seconds.div_ceil(60)),
        _ => format!("{}h", seconds / 3600),
    }
}

/// The item a list holds for this declaration, by identity and place.
fn find<'a>(
    items: &'a [crate::model::action::Item],
    declaration: &Declaration,
) -> Option<&'a crate::model::action::Item> {
    items.iter().find(|item| {
        item.declaration.identity == declaration.identity
            && item.declaration.provenance == declaration.provenance
    })
}

/// Whether the execute pass holds this declaration: outside the unit
/// `--only` names, or privileged under `--no-privileged`.
pub fn held(only: Option<&str>, skip_privileged: bool, declaration: &Declaration) -> bool {
    only.is_some_and(|only| !declaration.unit.is_named(only))
        || (skip_privileged && declaration.privileged)
}

/// What the config reads from a plan item under the run's scope: that
/// nothing moved when the execute pass holds it, its verdict otherwise.
pub fn scoped(
    only: Option<&str>,
    skip_privileged: bool,
    item: &crate::model::action::Item,
) -> Truth {
    if held(only, skip_privileged, &item.declaration) {
        Truth::UNCHANGED
    } else {
        truth_of(&item.action)
    }
}

pub const fn truth_of(action: &Action) -> Truth {
    let (changed, present) = match action {
        Action::InSync | Action::Unchecked => (false, true),
        Action::Create => (true, false),
        Action::Change { .. } => (true, true),
    };
    Truth {
        changed,
        present,
        failed: false,
        version: None,
    }
}
