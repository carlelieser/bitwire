//! `remove_dir_if_empty`: a folder goes only when nothing is beneath it,
//! as a non-recursive rmdir behaves (A-113).

use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind};

use super::State;
use super::rules::error;

impl State {
    pub(super) fn remove_dir_if_empty(&mut self, folder: &Path) -> Result<(), StorageError> {
        let removed = self.remove_empty(folder);
        self.note("remove_dir_if_empty", folder, &removed);
        removed
    }

    fn remove_empty(&mut self, folder: &Path) -> Result<(), StorageError> {
        const OPERATION: &str = "remove_dir_if_empty";
        self.fail_if_asked(OPERATION, folder)?;
        let is_link = self.links.contains_key(folder);
        if is_link || self.file_key(folder).is_some() {
            return Err(error(StorageErrorKind::PermissionDenied, OPERATION, Some(folder)));
        }
        if self.holds_anything(folder) {
            return Err(error(StorageErrorKind::NotEmpty, OPERATION, Some(folder)));
        }
        self.folders.retain(|held, _| !self.folding.is_same(held, folder));
        Ok(())
    }

    /// Whether a file, part, link, or folder is anywhere beneath `folder`.
    fn holds_anything(&self, folder: &Path) -> bool {
        let is_beneath = |path: &Path| path != folder && path.starts_with(folder);
        let open = self.parts.values().filter(|part| !part.is_unlinked);
        let parts = open.map(|part| part.target.as_path());
        let mut held = self.files.keys().map(|path| path.as_path());
        let mut others = self.closed.keys().map(|path| path.as_path()).chain(parts);
        let mut named = self
            .links
            .keys()
            .chain(self.folders.keys())
            .map(|path| path.as_path());
        held.any(is_beneath) || others.any(is_beneath) || named.any(is_beneath)
    }
}
