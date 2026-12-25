//! `relocate` and `discard`: a closed part moved to another target, and a
//! part deleted, as a volume does them.

use std::path::Path;

use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StorageErrorKind};

use super::State;
use super::rules::{error, unknown};

impl State {
    pub(super) fn relocate(&mut self, from: &Path, to: &Path) -> Result<(), StorageError> {
        let is_open = self
            .parts
            .values()
            .any(|part| !part.is_unlinked && (part.target == from || part.target == to));
        let is_taken = self.closed.contains_key(to) || self.files.contains_key(to);
        if is_open || is_taken {
            return Err(error(StorageErrorKind::AlreadyExists, "relocate", Some(to)));
        }
        if let Some(data) = self.closed.remove(from) {
            self.closed.insert(to.to_owned(), data);
        }
        Ok(())
    }

    pub(super) fn discard(&mut self, part: PartHandle) -> Result<(), StorageError> {
        self.refuse_finished(&part, "discard")?;
        let part = self.parts.remove(&part.id()).ok_or_else(|| unknown("discard"))?;
        let refused = self.fail_if_asked("discard", &part.target);
        self.note("discard", &part.target, &refused);
        // A part the disk says is not there is gone, as it is on a real disk.
        let is_kept = refused
            .as_ref()
            .is_err_and(|error| error.kind != StorageErrorKind::NotFound);
        if is_kept {
            self.closed.insert(part.target, part.data);
        } else {
            self.unlink(&part.target);
        }
        refused
    }
}
