//! The system's Trash. Windows and freedesktop systems give a file back on
//! request; macOS gives files back only through the Finder, so there a
//! trashed file stays in the Trash.

use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind};

#[cfg(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
pub use restorable::{give_back, take};
#[cfg(target_os = "macos")]
pub use unrestorable::{give_back, take};

#[cfg(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
mod restorable {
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
}

/// Asks the system rather than Finder, which would need the person's
/// permission to be controlled.
#[cfg(target_os = "macos")]
mod unrestorable {
    use std::path::Path;

    use bw_core::ports::{StorageError, StorageErrorKind, Trashed};
    use trash::macos::{DeleteMethod, TrashContextExtMacos};

    use super::failure;

    pub fn take(path: &Path) -> Result<Trashed, StorageError> {
        let mut context = trash::TrashContext::new();
        context.set_delete_method(DeleteMethod::NsFileManager);
        context
            .delete(path)
            .map_err(|error| failure("trash", path, &error))?;
        Ok(Trashed::Final)
    }

    pub fn give_back(_trashed: &str, path: &Path) -> Result<(), StorageError> {
        Err(StorageError {
            kind: StorageErrorKind::Other,
            operation: "restore",
            path: Some(path.to_owned()),
            message: "this system's Trash gives files back only through the Finder".to_owned(),
        })
    }
}

fn failure(operation: &'static str, path: &Path, error: &trash::Error) -> StorageError {
    StorageError {
        kind: StorageErrorKind::Other,
        operation,
        path: Some(path.to_owned()),
        message: error.to_string(),
    }
}
