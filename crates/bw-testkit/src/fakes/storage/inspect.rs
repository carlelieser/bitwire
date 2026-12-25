use std::path::Path;

use super::MemoryStorage;

impl MemoryStorage {
    pub fn file(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().files.get(path).cloned()
    }

    pub fn trashed(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().trash.newest(path)
    }
}
