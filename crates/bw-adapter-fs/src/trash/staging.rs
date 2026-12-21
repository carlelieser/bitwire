//! Bringing a file back through a Trash that would put it at its old name
//! whether or not that name is free. The Trash puts it in a folder made
//! for it beside that name, which nothing else can know of, and a
//! no-replace move takes it the last step.

use std::io;
use std::path::{Path, PathBuf};

use bw_core::path::numbered;
use bw_core::ports::{StorageError, StorageErrorKind};

use crate::io::storage_error;
use crate::noreplace::Mover;
use crate::trash::handle;

const FOLDER: &str = ".bitwire-restore";

/// A folder this process made, beside the name a file comes back to.
/// Dropping it removes it if it is empty, and never anything in it.
pub(crate) struct Staging {
    folder: PathBuf,
}

impl Staging {
    /// Makes the folder beside `path`, and `path`'s own folder again if it
    /// was deleted.
    pub(crate) fn beside(path: &Path) -> Result<Self, StorageError> {
        handle::reopen_folder(path)?;
        let wanted = path.with_file_name(FOLDER);
        let mut attempt = 0;
        loop {
            let candidate = if attempt == 0 {
                wanted.clone()
            } else {
                numbered(&wanted, attempt)
            };
            match std::fs::create_dir(&candidate) {
                Ok(()) => return Ok(Self { folder: candidate }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
                Err(error) => return Err(storage_error("restore", &candidate, &error)),
            }
        }
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Moves the file the Trash put here under `path`'s name on to `path`,
    /// unless that is taken. A file that cannot go on goes back to the
    /// Trash through `retrash`, and the error says why it did not come back.
    pub(crate) fn settle(
        self,
        path: &Path,
        mover: Mover,
        retrash: impl FnOnce(&Path) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        let staged = self.folder.join(path.file_name().unwrap_or_default());
        let Err(error) = mover.move_if_free(&staged, path) else {
            return Ok(());
        };
        let why = handle::not_moved(path, &error);
        match retrash(&staged) {
            Ok(()) => Err(why),
            Err(stuck) => Err(left_at(&staged, &why, &stuck)),
        }
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // A folder that still holds a file stays, so the file is not lost.
        drop(std::fs::remove_dir(&self.folder));
    }
}

fn left_at(staged: &Path, why: &StorageError, stuck: &StorageError) -> StorageError {
    StorageError {
        kind: StorageErrorKind::Other,
        operation: "restore",
        path: Some(staged.to_owned()),
        message: format!(
            "{}, and the file could not go back to the Trash ({}), so it is at {}",
            why.message,
            stuck.message,
            staged.display()
        ),
    }
}

#[cfg(test)]
mod tests;
