//! Text forms of domain values in the database.
//!
//! States are stored as `name`, `name:detail`, or `name:detail:step`, for
//! example `paused:input_required:2` or `failed:network`.

use bw_core::job::{Failure, JobErrorKind, PauseReason, State, StepIndex};
use bw_core::locator::Locator;
use bw_core::ports::{StateError, StateErrorKind};
use rusqlite::types::Type;

pub fn encode_state(state: State) -> String {
    let with_step = |head: String, step: Option<StepIndex>| match step {
        Some(StepIndex(step)) => format!("{head}:{step}"),
        None => head,
    };
    match state {
        State::Queued => "queued".into(),
        State::Starting => "starting".into(),
        State::Resolving => "resolving".into(),
        State::Active => "active".into(),
        State::Waiting => "waiting".into(),
        State::Verifying => "verifying".into(),
        State::PostProcessing { step } => format!("post_processing:{}", step.0),
        State::Complete => "complete".into(),
        State::Failed(failure) => with_step(format!("failed:{}", failure.kind.name()), failure.failed_step),
        State::Paused { reason, resume_step } => with_step(format!("paused:{}", reason.name()), resume_step),
    }
}

pub fn decode_state(text: &str) -> Option<State> {
    let mut parts = text.split(':');
    let head = parts.next()?;
    let detail = parts.next();
    let step = match parts.next() {
        Some(step) => Some(StepIndex(step.parse().ok()?)),
        None => None,
    };
    let state = match (head, detail) {
        ("queued", None) => State::Queued,
        ("starting", None) => State::Starting,
        ("resolving", None) => State::Resolving,
        ("active", None) => State::Active,
        ("waiting", None) => State::Waiting,
        ("verifying", None) => State::Verifying,
        ("complete", None) => State::Complete,
        ("post_processing", Some(step)) => State::PostProcessing {
            step: StepIndex(step.parse().ok()?),
        },
        ("failed", Some(kind)) => State::Failed(Failure {
            kind: JobErrorKind::from_name(kind)?,
            failed_step: step,
        }),
        ("paused", Some(reason)) => State::Paused {
            reason: PauseReason::from_name(reason)?,
            resume_step: step,
        },
        _ => return None,
    };
    let has_stray_step = step.is_some() && !matches!(state, State::Failed(_) | State::Paused { .. });
    (!has_stray_step).then_some(state)
}

pub fn encode_locator(locator: &Locator) -> String {
    match locator {
        Locator::Url(url) => url.to_string(),
        Locator::Magnet(magnet) => magnet.as_str().to_owned(),
        Locator::File(path) => {
            url::Url::from_file_path(path).map_or_else(|()| path.display().to_string(), |url| url.to_string())
        }
    }
}

/// A conversion error for a column that no longer decodes.
pub fn corrupt(column: usize, what: &str, value: &str) -> rusqlite::Error {
    let message = format!("stored {what} {value:?} does not decode");
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, message.into())
}

pub fn to_sql_int(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

pub fn from_sql_int(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// Maps SQLite errors to the port's error kinds.
pub fn state_error(error: rusqlite::Error) -> StateError {
    let kind = match &error {
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY =>
        {
            StateErrorKind::MissingParent
        }
        rusqlite::Error::FromSqlConversionFailure(..) | rusqlite::Error::InvalidColumnType(..) => {
            StateErrorKind::Corrupt
        }
        _ => StateErrorKind::Io,
    };
    StateError::new(kind, error.to_string())
}
