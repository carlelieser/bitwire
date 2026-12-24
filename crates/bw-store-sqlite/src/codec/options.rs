//! A job's options as the `options` column keeps them: a JSON object.

use std::path::PathBuf;

use bw_core::category::FolderKept;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{JobConflict, JobRecord};
use bw_core::text_bounds::JobText;

use crate::option_keys as key;

/// `{"directory": "...", "maxConnections": 4, "downloadLimit": 500000,
/// "conflict": "...", "fileReplaced": true, "folderKept": {...},
/// "truncated": ["mime"]}`, all but `conflict` only when set. Directories arrive as JSON strings over RPC, so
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
    if let Some(kept) = &job.folder_kept {
        let kept = serde_json::to_value(kept).expect("a kept folder is JSON");
        options.insert(key::FOLDER_KEPT.to_owned(), kept);
    }
    if !job.truncated.is_empty() {
        let cut = serde_json::to_value(&job.truncated).expect("text names are JSON strings");
        options.insert(key::TRUNCATED.to_owned(), cut);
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

/// The texts cut as they were stored; `None` when the JSON is damaged. A
/// name this version does not know is left out, as the text it named is
/// one this version never shows.
pub fn decode_truncated(text: &str) -> Option<Vec<JobText>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    let Some(names) = options.get(key::TRUNCATED) else {
        return Some(Vec::new());
    };
    let names = names.as_array()?;
    let known = names
        .iter()
        .filter_map(|name| serde_json::from_value(name.clone()).ok());
    Some(known.collect())
}

/// Why category sorting kept the job's folder; `None` when the JSON is
/// damaged. A reason this version does not know reads as none, as it
/// could not show it.
pub fn decode_folder_kept(text: &str) -> Option<Option<FolderKept>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    let kept = options.get(key::FOLDER_KEPT).cloned();
    Some(kept.and_then(|kept| serde_json::from_value(kept).ok()))
}
