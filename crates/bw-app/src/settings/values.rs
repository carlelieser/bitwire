//! The refusals of a setting's value.

use std::path::Path;

use bw_core::api::ErrorField;
use bw_core::folder_rule::FolderRule;
use bw_core::ports::{StorageErrorKind, StoragePort};
use bw_core::setting_rules::SettingRefusal;

use super::parse::Refusal;
use crate::{AppError, FolderRefusal};

/// Refuses a folder that is missing, is a file, or cannot be written to.
pub(crate) async fn usable_folder(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
    match folder_problem(storage, folder).await? {
        Some(rule) => Err(folder_refused("storage.default_dir", rule)),
        None => Ok(()),
    }
}

/// The rule `folder` breaks as a place for downloads: it is missing, is a
/// file, or cannot be written to; `None` when it can take them.
pub(crate) async fn folder_problem(
    storage: &dyn StoragePort,
    folder: &Path,
) -> Result<Option<FolderRule>, AppError> {
    let Err(error) = storage.check_folder(folder).await else {
        return Ok(None);
    };
    match error.kind {
        StorageErrorKind::NotFound => Ok(Some(FolderRule::NotFound)),
        StorageErrorKind::NotADirectory => Ok(Some(FolderRule::NotADirectory)),
        StorageErrorKind::PermissionDenied => Ok(Some(FolderRule::NotWritable)),
        _ => Err(AppError::Storage(error)),
    }
}

/// What the engine says of a folder that breaks `rule`, after its key.
pub(crate) fn folder_reason(rule: FolderRule) -> &'static str {
    match rule {
        FolderRule::NotAbsolute => "is not an absolute path",
        FolderRule::NotFound => "is not an existing folder",
        FolderRule::NotADirectory => "is not a folder",
        FolderRule::NotWritable => "is not writable",
    }
}

/// The refusal of the download folder `key`, with the rule it breaks.
fn folder_refused(key: &str, rule: FolderRule) -> AppError {
    AppError::Folder(FolderRefusal {
        field: ErrorField::StorageDefaultDir,
        rule,
        path: Some(key.to_owned()),
        reason: format!("{key} {}", folder_reason(rule)),
    })
}

pub(crate) fn invalid(key: &str, reason: &str) -> AppError {
    AppError::InvalidInput(format!("{key} {reason}"))
}

/// A refused value of `key`; a speed limit's and `history.retention`'s
/// carry their rule, and a folder's its own.
pub(crate) fn refused_value(key: &str, refusal: Refusal) -> AppError {
    match refusal {
        Refusal::Reason(reason) => invalid(key, &reason),
        Refusal::Allowed(allowed) => AppError::Setting(SettingRefusal {
            key: key.to_owned(),
            allowed,
        }),
        Refusal::Limit(refusal) => AppError::Limit(refusal),
        Refusal::Category(refusal) => AppError::Category(refusal),
        Refusal::Retention(rule) => AppError::Retention(rule),
        Refusal::Proxy(field, reason) => AppError::Proxy {
            field,
            reason: format!("{key} {reason}"),
        },
        Refusal::Folder(rule, reason) => AppError::Folder(FolderRefusal {
            field: ErrorField::StorageDefaultDir,
            rule,
            path: Some(key.to_owned()),
            reason: format!("{key} {reason}"),
        }),
    }
}
