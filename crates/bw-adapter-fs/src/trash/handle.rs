use std::io;
use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind};

pub(crate) fn join(stamp: &str, place: &str) -> String {
    format!("{stamp}\n{place}")
}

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

pub(crate) fn gone(path: &Path) -> StorageError {
    StorageError {
        kind: StorageErrorKind::NotFound,
        operation: "restore",
        path: Some(path.to_owned()),
        message: "the Trash no longer holds this file".to_owned(),
    }
}

pub(crate) fn reopen_folder(path: &Path) -> Result<(), StorageError> {
    let Some(folder) = path.parent() else {
        return Ok(());
    };
    std::fs::create_dir_all(folder).map_err(|error| crate::io::storage_error("restore", folder, &error))
}

pub(crate) fn not_moved(path: &Path, error: &io::Error) -> StorageError {
    let mut failure = crate::io::storage_error("restore", path, error);
    if error.kind() == io::ErrorKind::AlreadyExists {
        "a file with this name is already in the folder".clone_into(&mut failure.message);
    }
    failure
}
