//! `create_part`: a new part with its head, flushed, only where the target
//! has none open or closed.

use std::path::Path;

use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StorageErrorKind};

use super::rules::error;
use super::{Part, State};

impl State {
    pub(super) fn create_part(&mut self, path: &Path, head: &[u8]) -> Result<PartHandle, StorageError> {
        let refused = self.refuse_create(path);
        self.note("create_part", path, &refused);
        refused?;
        self.next_part += 1;
        let id = self.next_part;
        let part = Part {
            target: path.to_owned(),
            data: head.to_vec(),
            flushed: head.to_vec(),
            is_unlinked: false,
            is_finished: false,
        };
        self.parts.insert(id, part);
        Ok(PartHandle::new(id))
    }

    fn refuse_create(&mut self, path: &Path) -> Result<(), StorageError> {
        let folder = path.parent().unwrap_or(path);
        if self.folder(folder) == Some(false) {
            return Err(error(
                StorageErrorKind::PermissionDenied,
                "create_part",
                Some(path),
            ));
        }
        let is_open = self
            .parts
            .values()
            .any(|part| !(part.is_unlinked || part.is_finished) && part.target == path);
        if is_open || self.closed.contains_key(path) {
            return Err(error(StorageErrorKind::AlreadyExists, "create_part", Some(path)));
        }
        self.fail_if_asked("create_part", path)
    }
}
