//! Text forms of domain values in the database.
//!
//! States are stored as `name`, `name:detail`, or `name:detail:step`, for
//! example `paused:input_required:2` or `failed:network`. Validators are
//! `etag:<tag>`, `modified:<seconds>`, `btih:<hex>`, `btmh:<hex>`, or
//! `opaque:<value>`; job options are a JSON object.

use std::path::PathBuf;

use bw_core::checksum::Digest;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State, StepIndex};
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{HostProfile, JobConflict, JobRecord, QueueRecord, StateError, StateErrorKind};
use bw_core::time::Timestamp;
use bw_core::validator::{InfoHash, Validator};
use rusqlite::Row;
use rusqlite::types::Type;

use crate::option_keys as key;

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

pub fn encode_validator(validator: &Validator) -> String {
    match validator {
        Validator::StrongEtag(tag) => format!("etag:{tag}"),
        Validator::LastModified(at) => format!("modified:{}", at.0),
        Validator::InfoHash(InfoHash::V1(hash)) => {
            format!("btih:{}", Digest::from_bytes(hash.to_vec()).to_hex())
        }
        Validator::InfoHash(InfoHash::V2(hash)) => {
            format!("btmh:{}", Digest::from_bytes(hash.to_vec()).to_hex())
        }
        Validator::Opaque(value) => format!("opaque:{value}"),
    }
}

pub fn decode_validator(text: &str) -> Option<Validator> {
    let (kind, value) = text.split_once(':')?;
    let hash_bytes = || Digest::from_hex(value).map(|digest| digest.as_bytes().to_vec());
    match kind {
        "etag" => Some(Validator::StrongEtag(value.to_owned())),
        "modified" => Some(Validator::LastModified(Timestamp(value.parse().ok()?))),
        "btih" => Some(Validator::InfoHash(InfoHash::V1(hash_bytes()?.try_into().ok()?))),
        "btmh" => Some(Validator::InfoHash(InfoHash::V2(hash_bytes()?.try_into().ok()?))),
        "opaque" => Some(Validator::Opaque(value.to_owned())),
        _ => None,
    }
}

/// `{"directory": "...", "maxConnections": 4, "downloadLimit": 500000,
/// "conflict": "...", "fileReplaced": true}`, all but `conflict` only
/// when set. Directories arrive as JSON strings over RPC, so
/// they are UTF-8.
pub fn encode_options(job: &JobRecord) -> String {
    let mut options = serde_json::Map::new();
    if let Some(directory) = &job.directory {
        let text = directory.to_string_lossy().into_owned();
        options.insert(key::DIRECTORY.to_owned(), serde_json::Value::String(text));
    }
    if let Some(count) = job.max_connections {
        options.insert(key::MAX_CONNECTIONS.to_owned(), serde_json::Value::from(count));
    }
    if let Some(limit) = job.download_limit {
        options.insert(key::DOWNLOAD_LIMIT.to_owned(), serde_json::Value::from(limit));
    }
    options.insert(key::CONFLICT.to_owned(), encode_conflict(&job.conflict));
    if job.is_file_replaced {
        options.insert(key::FILE_REPLACED.to_owned(), serde_json::Value::Bool(true));
    }
    crate::swarm_options::encode(&mut options, job);
    serde_json::Value::Object(options).to_string()
}

/// Whether another job's download replaced the job's file; `None` when the
/// JSON is damaged.
pub fn decode_file_replaced(text: &str) -> Option<bool> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::FILE_REPLACED) {
        None => Some(false),
        Some(value) => value.as_bool(),
    }
}

/// The job's own connection limit from stored options; `None` when the
/// JSON is damaged.
pub fn decode_max_connections(text: &str) -> Option<Option<u16>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::MAX_CONNECTIONS) {
        None => Some(None),
        Some(count) => Some(Some(u16::try_from(count.as_u64()?).ok()?)),
    }
}

/// The stored value of a job's policy: one this version does not know is
/// written back as it was read.
fn encode_conflict(conflict: &JobConflict) -> serde_json::Value {
    let unknown = conflict.unknown.as_deref().map(serde_json::from_str);
    match unknown {
        Some(Ok(value)) => value,
        _ => serde_json::to_value(conflict.policy).expect("a conflict policy is a JSON string"),
    }
}

/// The conflict policy from stored options; `None` when the JSON is
/// damaged. A job stored before jobs kept their policy was always placed
/// under `Rename`, so it keeps that. A value this version does not know
/// never makes the job unreadable: the job acts under `Fail` and keeps it.
pub fn decode_conflict(text: &str) -> Option<JobConflict> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    let Some(conflict) = options.get(key::CONFLICT) else {
        return Some(ConflictPolicy::Rename.into());
    };
    let known = serde_json::from_value::<ConflictPolicy>(conflict.clone());
    Some(known.map_or_else(
        |_| JobConflict {
            policy: ConflictPolicy::Fail,
            unknown: Some(conflict.to_string()),
        },
        JobConflict::from,
    ))
}

/// The job's own download limit from stored options; `None` when the
/// JSON is damaged.
pub fn decode_download_limit(text: &str) -> Option<Option<u64>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::DOWNLOAD_LIMIT) {
        None => Some(None),
        Some(limit) => Some(Some(limit.as_u64()?)),
    }
}

/// The directory from stored options; `None` when the JSON is damaged.
pub fn decode_directory(text: &str) -> Option<Option<PathBuf>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::DIRECTORY) {
        None => Some(None),
        Some(directory) => Some(Some(PathBuf::from(directory.as_str()?))),
    }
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

/// The profile column holds JSON, so fields can be added without a migration.
pub fn encode_profile(profile: &HostProfile) -> String {
    serde_json::json!({ "connections": profile.connections }).to_string()
}

pub fn decode_profile(text: &str, updated_at: Timestamp) -> rusqlite::Result<HostProfile> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| corrupt(0, "host profile", text))?;
    let connections = value["connections"]
        .as_u64()
        .and_then(|count| u16::try_from(count).ok())
        .ok_or_else(|| corrupt(0, "host profile", text))?;
    Ok(HostProfile {
        connections,
        updated_at,
    })
}

/// A queue's folder and paused flag, as the `policy` column holds them.
pub fn encode_queue_policy(queue: &QueueRecord) -> String {
    let directory = queue
        .directory
        .as_deref()
        .map(|folder| folder.to_string_lossy().into_owned());
    let policy = serde_json::json!({
        "directory": directory,
        "paused": queue.is_paused,
        "download_limit": queue.download_limit,
    });
    policy.to_string()
}

/// What a queue's `policy` column holds.
pub struct QueuePolicy {
    pub directory: Option<PathBuf>,
    pub is_paused: bool,
    pub download_limit: Option<u64>,
}

pub fn decode_queue_policy(text: &str) -> rusqlite::Result<QueuePolicy> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| corrupt(3, "queue policy", text))?;
    Ok(QueuePolicy {
        directory: value["directory"].as_str().map(PathBuf::from),
        is_paused: value["paused"].as_bool().unwrap_or(false),
        download_limit: value["download_limit"].as_u64(),
    })
}

/// Parses a text column with `parse`, reporting what failed to decode.
pub fn parsed<T>(
    row: &Row<'_>,
    column: usize,
    what: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    parse(&text).ok_or_else(|| corrupt(column, what, &text))
}
