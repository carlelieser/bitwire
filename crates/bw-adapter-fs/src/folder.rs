//! Checking that a download folder is there and can be written to.

use std::fs::OpenOptions;
use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind};

use crate::io::storage_error;

/// Creating and removing a file is the one test of writability that holds
/// for every permission model.
pub fn check(folder: &Path) -> Result<(), StorageError> {
    let failed = |error: std::io::Error| storage_error("check_folder", folder, &error);
    if !folder.metadata().map_err(failed)?.is_dir() {
        return Err(StorageError {
            kind: StorageErrorKind::NotFound,
            operation: "check_folder",
            path: Some(folder.to_owned()),
            message: "not a folder".to_owned(),
        });
    }
    let probe = folder.join(format!(".bitwire-write-check-{}", std::process::id()));
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(failed)?;
    std::fs::remove_file(&probe).map_err(failed)
}
