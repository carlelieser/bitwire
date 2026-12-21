//! macOS. The system's file manager trashes the file and says where it put
//! it: in the Trash of the file's own volume, the home folder's or an
//! external volume's `.Trashes`. The move there keeps the file's identity,
//! so a no-replace move brings back that file and no other. Finder is not
//! asked: it would need the person's permission to be controlled.

use std::io;
use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind, Trashed};
use objc2_foundation::{NSFileManager, NSURL};

use crate::io::storage_error;
use crate::noreplace::Mover;
use crate::trash::handle;

pub fn take(path: &Path) -> Result<Trashed, StorageError> {
    let identity = handle::identity(path).map_err(|error| storage_error("trash", path, &error))?;
    let url = file_url(path)?;
    let mut resulting = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut resulting))
        .map_err(|error| refused(path, &error.to_string()))?;
    let held = resulting.and_then(|url| url.to_file_path());
    // A handle is text, so a place that is not names no file to give back.
    let place = held.as_deref().and_then(Path::to_str);
    Ok(place.map_or(Trashed::Final, |place| {
        Trashed::Restorable(handle::join(&identity, place))
    }))
}

/// Moves the file `trashed` names from the Trash to `path`, never over a
/// file there. A file that cannot come back stays in the Trash.
pub fn give_back(trashed: &str, path: &Path, mover: Mover) -> Result<(), StorageError> {
    let (identity, held) = handle::split(trashed, path)?;
    let held = Path::new(held);
    match handle::identity(held) {
        Ok(found) if found == identity => {}
        Ok(_) => return Err(handle::gone(path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(handle::gone(path)),
        Err(error) => return Err(storage_error("restore", held, &error)),
    }
    handle::reopen_folder(path)?;
    mover
        .move_if_free(held, path)
        .map_err(|error| handle::not_moved(path, &error))
}

/// The URL for `path`, refused when Foundation would name another file.
fn file_url(path: &Path) -> Result<objc2::rc::Retained<NSURL>, StorageError> {
    let url = NSURL::from_file_path(path).filter(|url| url.to_file_path().as_deref() == Some(path));
    url.ok_or_else(|| refused(path, "Foundation cannot name this file exactly"))
}

fn refused(path: &Path, message: &str) -> StorageError {
    StorageError {
        kind: StorageErrorKind::Other,
        operation: "trash",
        path: Some(path.to_owned()),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests;
