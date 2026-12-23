//! What a test reads back from [`MemoryStorage`]: its files, parts, and
//! Trash.

use std::path::Path;

use super::MemoryStorage;

impl MemoryStorage {
    /// The contents of a finalized file.
    pub fn file(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().files.get(path).cloned()
    }

    /// The bytes of the part of `target`, open or closed; `None` when it
    /// has none.
    pub fn part(&self, target: &Path) -> Option<Vec<u8>> {
        let state = self.lock();
        let open = state
            .parts
            .values()
            .find(|part| !part.is_finished && part.target == target);
        let open = open.map(|part| part.data.clone());
        open.or_else(|| state.closed.get(target).cloned())
    }

    /// The contents of the file last moved to the Trash from `path`, while
    /// the Trash holds it.
    pub fn trashed(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().trash.newest(path)
    }
}
