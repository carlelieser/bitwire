//! Windows and freedesktop systems, through the `trash` crate.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind, Trashed};
use trash::TrashItem;
use trash::os_limited::{list, restore_all};

use super::failure;
use crate::io::storage_error;

/// Trashes `path` and finds the item the Trash made of it: the one with
/// its name that was not there before.
pub fn take(path: &Path) -> Result<Trashed, StorageError> {
    let before = held_as(path, "trash")?;
    trash::TrashContext::new()
        .delete(path)
        .map_err(|error| failure("trash", path, &error))?;
    let after = held_as(path, "trash")?;
    let taken = after.into_iter().find(|id| !before.contains(id));
    Ok(taken.map_or(Trashed::Final, Trashed::Restorable))
}

pub fn give_back(trashed: &str, path: &Path) -> Result<(), StorageError> {
    match path.symlink_metadata() {
        Ok(_) => return Err(taken(path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(storage_error("restore", path, &error)),
    }
    let items = list().map_err(|error| failure("restore", path, &error))?;
    let item = items.into_iter().find(|item| id(item) == trashed);
    let item = item.ok_or_else(|| StorageError {
        kind: StorageErrorKind::NotFound,
        operation: "restore",
        path: Some(path.to_owned()),
        message: "the Trash no longer holds this file".to_owned(),
    })?;
    restore_all([item]).map_err(|error| match error {
        trash::Error::RestoreCollision { .. } => taken(path),
        other => failure("restore", path, &other),
    })
}

/// The ids of the items the Trash holds under `path`'s file name.
fn held_as(path: &Path, operation: &'static str) -> Result<HashSet<String>, StorageError> {
    let name = path.file_name().unwrap_or_default();
    let items = list().map_err(|error| failure(operation, path, &error))?;
    Ok(items.iter().filter(|item| item.name == name).map(id).collect())
}

fn id(item: &TrashItem) -> String {
    item.id.to_string_lossy().into_owned()
}

fn taken(path: &Path) -> StorageError {
    StorageError {
        kind: StorageErrorKind::AlreadyExists,
        operation: "restore",
        path: Some(path.to_owned()),
        message: "a file with this name is already in the folder".to_owned(),
    }
}
