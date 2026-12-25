//! Moving finished files to the Trash or Recycle Bin, and back, never over
//! a file that took the name meanwhile. The `trash` crate is named only in
//! `system`, since it gets no more releases.

pub(crate) mod handle;
#[cfg(any(
    test,
    windows,
    all(unix, not(target_vendor = "apple"), not(target_os = "android"))
))]
pub(crate) mod staging;
mod system;

use std::io;
use std::path::{Path, PathBuf};

use bw_core::path::numbered;
use bw_core::ports::{StorageError, StorageErrorKind, Trashed};

use crate::io::storage_error;
use crate::noreplace::Mover;

#[derive(Clone, Debug)]
pub enum Trash {
    System,
    Folder(PathBuf),
}

impl Trash {
    pub fn take(&self, path: &Path, mover: Mover) -> Result<Trashed, StorageError> {
        // A link is trashed itself, so a broken one still counts as there.
        let metadata = path
            .symlink_metadata()
            .map_err(|error| storage_error("trash", path, &error))?;
        if metadata.is_dir() {
            return Err(StorageError {
                kind: StorageErrorKind::IsFolder,
                operation: "trash",
                path: Some(path.to_owned()),
                message: "a folder has this name".to_owned(),
            });
        }
        match self {
            Self::System => system::take(path),
            Self::Folder(folder) => into_folder(folder, path, mover),
        }
    }

    pub fn give_back(&self, trashed: &str, path: &Path, mover: Mover) -> Result<(), StorageError> {
        match self {
            Self::System => system::give_back(trashed, path, mover),
            Self::Folder(_) => {
                handle::reopen_folder(path)?;
                mover
                    .move_if_free(Path::new(trashed), path)
                    .map_err(|error| handle::not_moved(path, &error))
            }
        }
    }
}

fn into_folder(folder: &Path, path: &Path, mover: Mover) -> Result<Trashed, StorageError> {
    let wanted = folder.join(path.file_name().unwrap_or_default());
    let mut attempt = 0;
    loop {
        let candidate = if attempt == 0 {
            wanted.clone()
        } else {
            numbered(&wanted, attempt)
        };
        match mover.move_if_free(path, &candidate) {
            Ok(()) => return Ok(Trashed::Restorable(candidate.to_string_lossy().into_owned())),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
            Err(error) => return Err(storage_error("trash", path, &error)),
        }
    }
}
