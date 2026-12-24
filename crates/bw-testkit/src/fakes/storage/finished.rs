//! Finished files opened to read, as a seeding torrent opens them. The
//! fake holds no links or special files, and reports every file as last
//! changed at the Unix epoch, so only its identity, new at each put,
//! tells a replaced file from the one it replaced.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bw_core::path::PartHandle;
use bw_core::ports::{FileIdentity, FinishedFile, StorageError, StorageErrorKind, placed_names};

use super::{Part, State, error};

impl State {
    pub(super) fn open_finished(
        &mut self,
        folder: &Path,
        placed: &str,
    ) -> Result<FinishedFile, StorageError> {
        let names = placed_names(placed);
        let names = names.ok_or_else(|| error(StorageErrorKind::NotFound, "open_finished", None))?;
        let file: PathBuf = names.iter().fold(folder.to_owned(), |path, name| path.join(name));
        let handle = self.open_file(&file)?;
        let size = self.parts[&handle.id()].data.len() as u64;
        let held = self.file_key(&file).unwrap_or(file);
        let mut identity = [0; 32];
        identity[..8].copy_from_slice(&self.identities[&held].to_le_bytes());
        Ok(FinishedFile {
            handle,
            size,
            modified: SystemTime::UNIX_EPOCH,
            identity: FileIdentity::from_bytes(identity),
        })
    }

    /// Puts `data` at `path` as a new file, with an identity of its own.
    pub(super) fn put_file(&mut self, path: PathBuf, data: Vec<u8>) {
        self.puts += 1;
        self.identities.insert(path.clone(), self.puts);
        self.files.insert(path, data);
    }

    fn open_file(&mut self, file: &Path) -> Result<PartHandle, StorageError> {
        let holds_files = self
            .files
            .keys()
            .any(|held| held != file && held.starts_with(file));
        if holds_files || self.folder(file).is_some() {
            return Err(error(StorageErrorKind::IsFolder, "open_finished", Some(file)));
        }
        let held = self.file_key(file);
        let data = held.and_then(|held| self.files.get(&held).cloned());
        let data = data.ok_or_else(|| error(StorageErrorKind::NotFound, "open_finished", Some(file)))?;
        self.next_part += 1;
        let part = Part {
            target: file.to_owned(),
            data,
            // Read only, so it is never written or kept by a crash.
            flushed: Vec::new(),
            is_finished: true,
            is_unlinked: false,
        };
        self.parts.insert(self.next_part, part);
        Ok(PartHandle::new(self.next_part))
    }

    /// Refuses `operation` on a finished file's handle, which only reads.
    pub(super) fn refuse_finished(
        &self,
        part: &PartHandle,
        operation: &'static str,
    ) -> Result<(), StorageError> {
        match self.parts.get(&part.id()) {
            Some(open) if open.is_finished => Err(error(
                StorageErrorKind::PermissionDenied,
                operation,
                Some(&open.target),
            )),
            _ => Ok(()),
        }
    }
}
