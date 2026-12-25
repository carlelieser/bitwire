//! The refusals of a setting's value.

use std::path::Path;

use bw_core::ports::{StorageErrorKind, StoragePort};
use bw_core::setting_rules::SettingRefusal;

use super::parse::Refusal;
use crate::AppError;

/// Refuses a folder that is missing or cannot be written to.
pub(crate) async fn usable_folder(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
    match folder_problem(storage, folder).await? {
        Some(reason) => Err(invalid("storage.default_dir", reason)),
        None => Ok(()),
    }
}

/// Why `folder` cannot take downloads: it is missing or cannot be written
/// to; `None` when it can.
pub(crate) async fn folder_problem(
    storage: &dyn StoragePort,
    folder: &Path,
) -> Result<Option<&'static str>, AppError> {
    let Err(error) = storage.check_folder(folder).await else {
        return Ok(None);
    };
    match error.kind {
        StorageErrorKind::NotFound => Ok(Some("is not an existing folder")),
        StorageErrorKind::PermissionDenied => Ok(Some("is not writable")),
        _ => Err(AppError::Storage(error)),
    }
}

pub(crate) fn invalid(key: &str, reason: &str) -> AppError {
    AppError::InvalidInput(format!("{key} {reason}"))
}

/// A refused value of `key`; a speed limit's and `history.retention`'s
/// carry their rule.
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
    }
}
