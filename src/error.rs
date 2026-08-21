//! Library-shaped errors. Rendering for humans happens in `out`; the
//! `Display` string is the "what happened" line, and `detail` carries
//! the lines that answer "what to do next".

use std::path::PathBuf;

/// Which pass a run was on when it went looking for a secret.
///
/// A secret is asked for twice: once while the plan is being drawn,
/// and again while the plan is being carried out. The two leave the
/// machine in different states, and the fourth question has to say
/// which one this was.
#[derive(Debug, Clone, Copy)]
pub enum Stage {
    Plan,
    Apply,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("HOME is not set")]
    NoHome,

    #[error("no config found")]
    ConfigMissing { dir: PathBuf },

    #[error("the config failed to load")]
    Script { detail: String },

    #[error("declarations conflict")]
    Conflicts(Vec<crate::model::analysis::Conflict>),

    #[error("the config points at files that do not exist")]
    MissingSources(Vec<(String, crate::model::Provenance)>),

    #[error(
        "the journal was written by a newer niwa (schema {found}, this niwa reads up to {supported})"
    )]
    JournalNewer { found: u32, supported: u32 },

    #[error("the journal cannot be read")]
    JournalUnreadable { detail: String },

    #[error("the journal cannot be written")]
    JournalUnwritable { detail: String },

    #[error("another apply is already running")]
    ApplyLocked { path: PathBuf },

    #[error("{doing} failed")]
    Apply { doing: String, detail: String },

    #[error("the config tree has uncommitted changes")]
    DirtyTree,

    #[error("apply needs a confirmation and no terminal is attached")]
    NeedsConfirmation,

    #[error("the secret `{name}` was not found")]
    SecretMissing {
        name: String,
        looked: Vec<String>,
        during: Stage,
    },

    #[error("pull walks differences one at a time and needs a terminal")]
    NeedsWalk,

    #[error("the config holds lines that read like credentials")]
    Gate(Vec<(String, usize, String)>),

    #[error("{identity} failed · {provenance}")]
    ResourceFailed {
        identity: String,
        provenance: String,
        command: String,
        code: Option<i32>,
        stderr: String,
    },
}

impl From<mlua::Error> for Error {
    /// A niwa error thrown inside a VM callback comes back out with
    /// its structure; anything else is a script failure whose message
    /// already carries `file:line`, because chunks are named after
    /// their config-relative paths.
    fn from(error: mlua::Error) -> Self {
        if let Some(recovered) = recover(&error) {
            return recovered;
        }
        Self::Script {
            detail: error.to_string(),
        }
    }
}

/// Walk an mlua error for a niwa error smuggled through the VM as an
/// external error, and rebuild it. Only the variants a verb renders
/// specially need recovering.
fn recover(error: &mlua::Error) -> Option<Error> {
    match error {
        mlua::Error::ExternalError(source) => {
            let error = source.downcast_ref::<Error>()?;
            match error {
                Error::ResourceFailed {
                    identity,
                    provenance,
                    command,
                    code,
                    stderr,
                } => Some(Error::ResourceFailed {
                    identity: identity.clone(),
                    provenance: provenance.clone(),
                    command: command.clone(),
                    code: *code,
                    stderr: stderr.clone(),
                }),
                Error::SecretMissing {
                    name,
                    looked,
                    during,
                } => Some(Error::SecretMissing {
                    name: name.clone(),
                    looked: looked.clone(),
                    during: *during,
                }),
                Error::Apply { doing, detail } => Some(Error::Apply {
                    doing: doing.clone(),
                    detail: detail.clone(),
                }),
                _ => None,
            }
        }
        mlua::Error::CallbackError { cause, .. } | mlua::Error::WithContext { cause, .. } => {
            recover(cause)
        }
        _ => None,
    }
}

impl Error {
    /// The everyday failure, in one breath: what was being done, and
    /// the system's own words about what happened.
    pub fn apply(doing: impl Into<String>, detail: impl std::fmt::Display) -> Self {
        Self::Apply {
            doing: doing.into(),
            detail: detail.to_string(),
        }
    }
}

impl Error {
    /// Follow-up lines for `out::Out::error`: what to do next, and any
    /// context worth a second line. An empty answer means the display
    /// line already says everything.
    pub fn detail(&self) -> Vec<String> {
        match self {
            Self::NoHome => vec!["set HOME and run niwa again".to_string()],
            Self::ConfigMissing { dir } => {
                // The voice rules contract paths under home to `~/`.
                let shown = crate::paths::contract_home(dir);
                vec![
                    format!("looked in {shown}"),
                    "run `niwa init` to scan this machine into a starter config".to_string(),
                    format!("or clone your config repo to {shown}"),
                ]
            }
            Self::Script { detail } => detail.lines().map(str::to_string).collect(),
            Self::Conflicts(conflicts) => {
                let mut lines = Vec::new();
                for conflict in conflicts {
                    lines.push(format!(
                        "{} is declared twice with different values:",
                        conflict.identity
                    ));
                    for location in &conflict.locations {
                        lines.push(format!("  {location}"));
                    }
                }
                lines.push("keep one, or move the override into a host file".to_string());
                lines
            }
            Self::MissingSources(missing) => missing
                .iter()
                .map(|(source, provenance)| format!("{provenance}: `{source}` does not exist"))
                .collect(),
            Self::JournalNewer { .. } => {
                vec!["update niwa, then run this again".to_string()]
            }
            Self::ApplyLocked { path } => vec![
                format!("the lock is {}", path.display()),
                "wait for the other run to finish · a crashed holder's lock releases by itself"
                    .to_string(),
            ],
            Self::Apply { detail, .. } => vec![detail.clone()],
            Self::DirtyTree => vec![
                "unattended applies run committed configs only: commit first".to_string(),
                "pass --dirty with --yes if you truly mean to apply uncommitted edits".to_string(),
            ],
            Self::NeedsConfirmation => {
                vec!["pass --yes to apply without a prompt".to_string()]
            }
            Self::SecretMissing { looked, during, .. } => {
                let mut lines: Vec<String> = looked
                    .iter()
                    .map(|place| format!("looked in {place}"))
                    .collect();
                lines.push(
                    "seal it with `niwa add secret <name>`, or store it with `security add-generic-password -s niwa -a <name> -w`"
                        .to_string(),
                );
                // The fourth question, and the two passes answer it
                // differently. A secret looked for while the plan is
                // being drawn stops the run with the machine as it
                // was. One looked for while the plan is being carried
                // out stops it with whatever the run reached still on
                // the machine, and that may be nothing. How much it
                // was is apply's own count, on the line after this
                // one.
                lines.push(match during {
                    Stage::Plan => "nothing changed · the plan stops before any work".to_string(),
                    Stage::Apply => "work already done is kept · re-run to continue".to_string(),
                });
                lines
            }
            Self::NeedsWalk => {
                vec!["pass --all to stage everything and review with `git diff`".to_string()]
            }
            Self::Gate(hits) => {
                let mut lines: Vec<String> = hits
                    .iter()
                    .map(|(file, line, reason)| format!("{file}:{line} looks like {reason}"))
                    .collect();
                lines.push(
                    "move real secrets into the keychain or secrets/<name>.age; niwa never commits sealed files in the clear"
                        .to_string(),
                );
                lines
            }
            Self::ResourceFailed {
                command,
                code,
                stderr,
                ..
            } => {
                let mut lines = vec![code.map_or_else(
                    || format!("{command} (no exit: killed at the deadline, or not found)"),
                    |code| format!("{command} (exit {code})"),
                )];
                lines.extend(stderr.lines().map(str::to_string));
                lines
            }
            Self::JournalUnreadable { detail } => vec![
                detail.clone(),
                "run `niwa doctor`; the journal file lives under ~/.local/state/niwa".to_string(),
            ],
            Self::JournalUnwritable { detail } => vec![
                detail.clone(),
                "check the disk space and the permissions on ~/.local/state/niwa".to_string(),
            ],
        }
    }
}
