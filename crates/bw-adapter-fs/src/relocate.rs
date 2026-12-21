//! Moving a closed part to another name or folder (a job renamed or moved
//! before it finishes).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bw_core::ports::{StorageError, StorageErrorKind};

use crate::io::storage_error;
use crate::part::part_path;

pub fn taken(target: &Path, message: &str) -> StorageError {
    StorageError {
        kind: StorageErrorKind::AlreadyExists,
        operation: "relocate",
        path: Some(target.to_owned()),
        message: message.to_owned(),
    }
}

/// Renames the part of `from` to the part of `to`; copies it when the two
/// are on different volumes.
pub fn move_part(from: &Path, to: &Path) -> Result<(), StorageError> {
    let (source, destination) = (part_path(from), part_path(to));
    if !exists(&source)? {
        return Ok(());
    }
    let is_held = crate::claim::is_held(to).map_err(|error| storage_error("relocate", to, &error))?;
    if exists(&destination)? || is_held {
        return Err(taken(to, "a file with this name is already in the folder"));
    }
    let failed = |error: std::io::Error| storage_error("relocate", &destination, &error);
    if let Some(folder) = destination.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    match std::fs::rename(&source, &destination) {
        Err(error) if error.kind() == ErrorKind::CrossesDevices => copy_then_remove(&source, &destination),
        renamed => renamed.map_err(failed),
    }
}

fn copy_then_remove(source: &PathBuf, destination: &PathBuf) -> Result<(), StorageError> {
    std::fs::copy(source, destination).map_err(|error| storage_error("relocate", destination, &error))?;
    std::fs::remove_file(source).map_err(|error| storage_error("relocate", source, &error))
}

fn exists(path: &Path) -> Result<bool, StorageError> {
    path.try_exists()
        .map_err(|error| storage_error("relocate", path, &error))
}
