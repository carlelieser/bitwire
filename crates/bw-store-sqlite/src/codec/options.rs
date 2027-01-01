use std::path::PathBuf;

use bw_core::category::FolderKept;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{JobConflict, JobRecord};
use bw_core::text_bounds::CutTexts;

use crate::option_keys as key;

/// All but `conflict` only when set; a directory that is not valid Unicode
/// is refused.
pub fn encode_options(job: &JobRecord) -> rusqlite::Result<String> {
    let mut options = serde_json::Map::new();
    if let Some(directory) = &job.placement.directory {
        let text = super::path_text(directory)?.to_owned();
        options.insert(key::DIRECTORY.to_owned(), serde_json::Value::String(text));
    }
    if let Some(count) = job.limits.max_connections {
        options.insert(key::MAX_CONNECTIONS.to_owned(), serde_json::Value::from(count));
    }
    if let Some(limit) = job.limits.download_limit {
        options.insert(key::DOWNLOAD_LIMIT.to_owned(), serde_json::Value::from(limit));
    }
    options.insert(key::CONFLICT.to_owned(), encode_conflict(&job.placement.conflict));
    if job.placement.is_file_replaced {
        options.insert(key::FILE_REPLACED.to_owned(), serde_json::Value::Bool(true));
    }
    if let Some(kept) = &job.placement.folder_kept {
        let kept = serde_json::to_value(kept).expect("a kept folder is JSON");
        options.insert(key::FOLDER_KEPT.to_owned(), kept);
    }
    let cut = job.cut_texts();
    if !cut.is_empty() {
        let cut = serde_json::to_value(&cut).expect("text names are JSON strings");
        options.insert(key::CUT.to_owned(), cut);
    }
    crate::swarm_options::encode(&mut options, job);
    Ok(serde_json::Value::Object(options).to_string())
}

pub fn decode_file_replaced(text: &str) -> Option<bool> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::FILE_REPLACED) {
        None => Some(false),
        Some(value) => value.as_bool(),
    }
}

pub fn decode_max_connections(text: &str) -> Option<Option<u16>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::MAX_CONNECTIONS) {
        None => Some(None),
        Some(count) => Some(Some(u16::try_from(count.as_u64()?).ok()?)),
    }
}

/// One this version does not know is written back as it was read.
fn encode_conflict(conflict: &JobConflict) -> serde_json::Value {
    let unknown = conflict.unknown.as_deref().map(serde_json::from_str);
    match unknown {
        Some(Ok(value)) => value,
        _ => serde_json::to_value(conflict.policy).expect("a conflict policy is a JSON string"),
    }
}

/// A job stored before jobs kept their policy was always placed under
/// `Rename`, so it keeps that. An unknown value never makes the job
/// unreadable: the job acts under `Fail` and keeps it.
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

pub fn decode_download_limit(text: &str) -> Option<Option<u64>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::DOWNLOAD_LIMIT) {
        None => Some(None),
        Some(limit) => Some(Some(limit.as_u64()?)),
    }
}

pub fn decode_directory(text: &str) -> Option<Option<PathBuf>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::DIRECTORY) {
        None => Some(None),
        Some(directory) => Some(Some(PathBuf::from(directory.as_str()?))),
    }
}

/// An unknown name is left out, as the text it named is one this version
/// never shows.
pub fn decode_cut(text: &str) -> Option<CutTexts> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    match options.get(key::CUT) {
        None => Some(CutTexts::default()),
        Some(names) => serde_json::from_value(names.clone()).ok(),
    }
}

/// An unknown reason reads as none, as this version could not show it.
pub fn decode_folder_kept(text: &str) -> Option<Option<FolderKept>> {
    let options: serde_json::Value = serde_json::from_str(text).ok()?;
    let kept = options.get(key::FOLDER_KEPT).cloned();
    Some(kept.and_then(|kept| serde_json::from_value(kept).ok()))
}
