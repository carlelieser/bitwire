//! Opening a finished file to read, as a seeding torrent does. A link at
//! the name is never followed: it could lead out of the job's folder.

use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::Arc;

use bw_core::ports::{StorageError, StorageErrorKind};

use crate::io::storage_error;
use crate::parts::OpenPart;
use crate::writer::Queue;

const OPERATION: &str = "open_finished";

pub(crate) fn open_finished(target: &Path) -> Result<OpenPart, StorageError> {
    let failed = |error: io::Error| storage_error(OPERATION, target, &error);
    let seen = std::fs::symlink_metadata(target).map_err(failed)?;
    check_kind(target, &seen)?;
    let file = open_read_only(target).map_err(failed)?;
    let opened = file.metadata().map_err(failed)?;
    check_kind(target, &opened)?;
    if !is_same_file(&seen, &opened) {
        return Err(refused(
            target,
            StorageErrorKind::NotFound,
            "the file changed as it opened",
        ));
    }
    Ok(OpenPart {
        target: target.to_owned(),
        queue: Arc::new(Queue::new(target.to_owned(), file)),
        is_finished: true,
    })
}

/// The refusal of a write, finalize, or discard of a finished file's handle.
pub(crate) fn read_only(operation: &'static str, target: &Path) -> StorageError {
    StorageError {
        kind: StorageErrorKind::PermissionDenied,
        operation,
        path: Some(target.to_owned()),
        message: "a finished file opened for seeding is only read".to_owned(),
    }
}

fn check_kind(target: &Path, metadata: &Metadata) -> Result<(), StorageError> {
    let kind = metadata.file_type();
    if kind.is_symlink() {
        return Err(refused(
            target,
            StorageErrorKind::NotFound,
            "a link is not followed",
        ));
    }
    if kind.is_dir() {
        return Err(refused(
            target,
            StorageErrorKind::IsFolder,
            "a folder is not a file",
        ));
    }
    Ok(())
}

fn refused(target: &Path, kind: StorageErrorKind, message: &str) -> StorageError {
    StorageError {
        kind,
        operation: OPERATION,
        path: Some(target.to_owned()),
        message: message.to_owned(),
    }
}

/// Opens without following a final link where the system can say so;
/// elsewhere the identity check after the open refuses a swapped name.
fn open_read_only(target: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(target)
}

#[cfg(unix)]
fn is_same_file(seen: &Metadata, opened: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (seen.dev(), seen.ino()) == (opened.dev(), opened.ino())
}

/// The open took the name itself, never a reparse point's target, and the
/// handle's own metadata was checked above.
#[cfg(windows)]
fn is_same_file(_seen: &Metadata, _opened: &Metadata) -> bool {
    true
}
