//! Checking that a download folder is there and can be written to, and
//! removing an empty one a removal leaves.

use std::fs::OpenOptions;
use std::io;
use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind};

use crate::io::storage_error;

/// Creating and removing a file is the one test of writability that holds
/// for every permission model. A file where the folder should be, or a
/// file in the way of its path, is `NotADirectory`, and nothing there is
/// `NotFound`.
pub fn check(folder: &Path) -> Result<(), StorageError> {
    let failed = |error: std::io::Error| storage_error("check_folder", folder, &error);
    let metadata = folder.metadata().map_err(|error| {
        let is_in_the_way = error.kind() == io::ErrorKind::NotADirectory;
        let mut refusal = failed(error);
        if is_in_the_way {
            refusal.kind = StorageErrorKind::NotADirectory;
        }
        refusal
    })?;
    if !metadata.is_dir() {
        return Err(StorageError {
            kind: StorageErrorKind::NotADirectory,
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

/// Removes `folder` only when it holds nothing: the system's own refusal
/// of a folder that is not empty is the check, so nothing in it is ever
/// removed. A link or a file at its name stays, never followed.
pub fn remove_if_empty(folder: &Path) -> Result<(), StorageError> {
    const OPERATION: &str = "remove_dir_if_empty";
    let refused = |kind, message: &str| StorageError {
        kind,
        operation: OPERATION,
        path: Some(folder.to_owned()),
        message: message.to_owned(),
    };
    match std::fs::symlink_metadata(folder) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(refused(
                StorageErrorKind::PermissionDenied,
                "not a folder of its own",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(storage_error(OPERATION, folder, &error)),
    }
    match std::fs::remove_dir(folder) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
            Err(refused(StorageErrorKind::NotEmpty, "the folder is not empty"))
        }
        Err(error) => Err(storage_error(OPERATION, folder, &error)),
    }
}
