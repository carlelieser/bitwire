//! How the in-memory storage reads names and decides conflicts, as a volume
//! does.

use std::path::{Path, PathBuf};

use bw_core::path::{ConflictPolicy, numbered};
use bw_core::ports::{StorageError, StorageErrorKind};

use super::{State, error};

impl State {
    /// The stored file whose name `path` is, as the volume compares names.
    pub(super) fn file_key(&self, path: &Path) -> Option<PathBuf> {
        self.files
            .keys()
            .find(|held| self.folding.is_same(held, path))
            .cloned()
    }

    /// Whether files can be made in the folder whose name `path` is, as the
    /// volume compares names; `None` when no folder has the name.
    pub(super) fn folder(&self, path: &Path) -> Option<bool> {
        self.folders
            .iter()
            .find(|(held, _)| self.folding.is_same(held, path))
            .map(|(_, &is_writable)| is_writable)
    }

    /// Refuses to trash a folder, or a file in a folder no file can leave.
    pub(super) fn refuse_trash(&mut self, path: &Path) -> Result<(), StorageError> {
        self.fail_if_asked("trash", path)?;
        if self.folder(path).is_some() {
            return Err(error(StorageErrorKind::IsFolder, "trash", Some(path)));
        }
        let folder = path.parent().unwrap_or(path);
        if self.folder(folder) == Some(false) {
            return Err(error(StorageErrorKind::PermissionDenied, "trash", Some(path)));
        }
        Ok(())
    }

    /// Where finalize puts `target` under `policy`, or why it cannot.
    pub(super) fn destination(&self, target: &Path, policy: ConflictPolicy) -> Result<PathBuf, StorageError> {
        if self.file_key(target).is_none() {
            return Ok(target.to_owned());
        }
        if policy != ConflictPolicy::Rename {
            return Err(error(StorageErrorKind::AlreadyExists, "finalize", Some(target)));
        }
        let free = (1..)
            .map(|n| numbered(target, n))
            .find(|path| self.file_key(path).is_none());
        Ok(free.expect("some numbered name is free"))
    }
}
