//! What `job.update` checks before it changes anything.

use std::path::Path;

use bw_core::filename::sanitize;
use bw_core::ports::{StorageErrorKind, StoragePort};

use crate::AppError;

/// Refuses a folder the job's file could not go in: the folder itself, or,
/// as `relocate` creates a missing one, the nearest folder above it.
pub(super) async fn writable(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
    let mut missing = None;
    for candidate in folder.ancestors() {
        match storage.check_folder(candidate).await {
            Err(error) if error.kind == StorageErrorKind::NotFound => {
                missing.get_or_insert(error);
            }
            checked => return checked.map_err(AppError::Storage),
        }
    }
    Err(AppError::Storage(
        missing.expect("a path's ancestors start with itself"),
    ))
}

/// A name that is a file name as given, apart from surrounding spaces.
pub(crate) fn valid_name(text: &str) -> Result<String, AppError> {
    let trimmed = text.trim();
    let cleaned = sanitize(trimmed);
    if trimmed.is_empty() || cleaned != trimmed {
        return Err(AppError::InvalidInput(format!("{text:?} is not a file name")));
    }
    Ok(cleaned)
}
