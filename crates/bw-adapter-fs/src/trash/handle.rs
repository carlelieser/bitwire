//! What a trashed file's handle holds: a stamp that tells this file from a
//! later one the Trash keeps under the same name, and where the Trash keeps
//! it.

use std::io;
use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind};

pub(crate) fn join(stamp: &str, place: &str) -> String {
    format!("{stamp}\n{place}")
}

/// The stamp and the place, or the error for a handle no Trash issued.
pub(crate) fn split<'a>(handle: &'a str, path: &Path) -> Result<(&'a str, &'a str), StorageError> {
    handle.split_once('\n').ok_or_else(|| gone(path))
}

/// A file's device and inode, which a move within its volume keeps.
#[cfg(unix)]
pub(crate) fn identity(path: &Path) -> io::Result<String> {
    use std::os::unix::fs::MetadataExt;
    let metadata = path.symlink_metadata()?;
    Ok(format!("{}:{}", metadata.dev(), metadata.ino()))
}

/// The error when the Trash no longer holds the file: it was emptied, or
/// the file was moved out.
pub(crate) fn gone(path: &Path) -> StorageError {
    StorageError {
        kind: StorageErrorKind::NotFound,
        operation: "restore",
        path: Some(path.to_owned()),
        message: "the Trash no longer holds this file".to_owned(),
    }
}

/// Makes the file's folder again when it was deleted since.
pub(crate) fn reopen_folder(path: &Path) -> Result<(), StorageError> {
    let Some(folder) = path.parent() else {
        return Ok(());
    };
    std::fs::create_dir_all(folder).map_err(|error| crate::io::storage_error("restore", folder, &error))
}

/// The error for a move back that did not happen; the file stays in the
/// Trash.
pub(crate) fn not_moved(path: &Path, error: &io::Error) -> StorageError {
    let mut failure = crate::io::storage_error("restore", path, error);
    if error.kind() == io::ErrorKind::AlreadyExists {
        "a file with this name is already in the folder".clone_into(&mut failure.message);
    }
    failure
}
