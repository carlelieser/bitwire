//! How the in-memory storage reads names, decides conflicts, and fails,
//! as a volume does.

use std::path::{Path, PathBuf};

use bw_core::path::{ConflictPolicy, PartHandle, numbered};
use bw_core::ports::{FreeSpace, StorageError, StorageErrorKind};

use super::{Part, State};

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

    /// Whether files can be made in `folder`, as `check_folder` reports.
    pub(super) fn check_folder(&self, folder: &Path) -> Result<(), StorageError> {
        match self.folder(folder) {
            None if self.file_key(folder).is_some() => Err(error(
                StorageErrorKind::NotADirectory,
                "check_folder",
                Some(folder),
            )),
            None => Err(error(StorageErrorKind::NotFound, "check_folder", Some(folder))),
            Some(false) => Err(error(
                StorageErrorKind::PermissionDenied,
                "check_folder",
                Some(folder),
            )),
            Some(true) => Ok(()),
        }
    }

    /// What `folder`'s volume has left, as `free_space` reports; plenty
    /// unless a test said otherwise.
    pub(super) fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError> {
        if let Some(space) = self.spaces.get(folder) {
            return Ok(space.clone());
        }
        if !self.folders.contains_key(folder) {
            return Err(error(StorageErrorKind::NotFound, "free_space", Some(folder)));
        }
        Ok(FreeSpace {
            volume: "Memory".to_owned(),
            available_bytes: u64::MAX,
        })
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

pub(super) fn error(kind: StorageErrorKind, operation: &'static str, path: Option<&Path>) -> StorageError {
    StorageError {
        kind,
        operation,
        path: path.map(Path::to_owned),
        message: format!("{kind:?}"),
    }
}

pub(super) fn unknown(operation: &'static str) -> StorageError {
    error(StorageErrorKind::UnknownPart, operation, None)
}

pub(super) fn to_index(offset: u64) -> usize {
    usize::try_from(offset).expect("in-memory offsets fit in usize")
}

impl State {
    pub(super) fn part(
        &mut self,
        part: &PartHandle,
        operation: &'static str,
    ) -> Result<&mut Part, StorageError> {
        self.parts.get_mut(&part.id()).ok_or_else(|| unknown(operation))
    }

    /// Fails `operation` once when the test asked for it.
    pub(super) fn fail_if_asked(&mut self, operation: &'static str, path: &Path) -> Result<(), StorageError> {
        if let Some((failing, kind)) = self.failing
            && failing == operation
        {
            self.failing = None;
            return Err(error(kind, operation, Some(path)));
        }
        match &mut self.failing_after {
            Some((failing, 0)) if *failing == operation => {
                Err(error(StorageErrorKind::Other, operation, Some(path)))
            }
            Some((failing, passing)) if *failing == operation => {
                *passing -= 1;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Takes `target`'s bytes off the disk; a handle still open on it
    /// keeps writing to nothing, as one does after its file is unlinked.
    pub(super) fn unlink(&mut self, target: &Path) {
        self.closed.remove(target);
        let open = self.parts.values_mut().filter(|part| part.target == target);
        open.for_each(|part| part.is_unlinked = true);
    }

    /// Fails when another handle discarded the part's target meanwhile.
    pub(super) fn linked(&self, part: &Part, target: &Path) -> Result<(), StorageError> {
        if part.is_unlinked {
            return Err(error(StorageErrorKind::NotFound, "finalize", Some(target)));
        }
        Ok(())
    }
}
