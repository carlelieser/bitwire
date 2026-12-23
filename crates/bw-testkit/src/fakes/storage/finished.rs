//! Finished files opened to read, as a seeding torrent opens them.

use std::path::Path;

use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StorageErrorKind};

use super::{Part, State, error};

impl State {
    pub(super) fn open_finished(&mut self, file: &Path) -> Result<PartHandle, StorageError> {
        if self.folder(file).is_some() {
            return Err(error(StorageErrorKind::IsFolder, "open_finished", Some(file)));
        }
        let held = self.file_key(file);
        let data = held.and_then(|held| self.files.get(&held).cloned());
        let data = data.ok_or_else(|| error(StorageErrorKind::NotFound, "open_finished", Some(file)))?;
        self.next_part += 1;
        let part = Part {
            target: file.to_owned(),
            data,
            is_finished: true,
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
