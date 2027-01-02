use std::path::PathBuf;

use bw_core::path::NameFolding;
use bw_core::ports::{FreeSpace, StorageErrorKind};

use super::MemoryStorage;

impl MemoryStorage {
    /// Stops as a crash does: every open part keeps only the bytes its
    /// last flush made durable, and is closed; a finished file's handle
    /// is closed with nothing kept, as `close` does.
    pub fn crash(&self) {
        let mut state = self.lock();
        let parts: Vec<_> = state.parts.drain().map(|(_, part)| part).collect();
        let kept = parts
            .into_iter()
            .filter(|part| !part.is_unlinked && !part.is_finished);
        for part in kept {
            state.closed.insert(part.target, part.flushed);
        }
    }

    #[must_use]
    pub fn with_folder(self, path: impl Into<PathBuf>) -> Self {
        self.lock().folders.insert(path.into(), true);
        self
    }

    #[must_use]
    pub fn with_read_only_folder(self, path: impl Into<PathBuf>) -> Self {
        self.lock().folders.insert(path.into(), false);
        self
    }

    #[must_use]
    pub fn with_free_space(self, path: impl Into<PathBuf>, volume: &str, available_bytes: u64) -> Self {
        let path = path.into();
        let space = FreeSpace {
            volume: volume.to_owned(),
            available_bytes,
        };
        let mut state = self.lock();
        state.folders.insert(path.clone(), true);
        state.spaces.insert(path, space);
        drop(state);
        self
    }

    #[must_use]
    pub fn with_name_folding(self, folding: NameFolding) -> Self {
        self.lock().folding = folding;
        self
    }

    pub fn put_file(&self, path: impl Into<PathBuf>, data: &[u8]) {
        self.lock().put_file(path.into(), data.to_vec());
    }

    pub fn put_folder(&self, path: impl Into<PathBuf>) {
        self.lock().folders.insert(path.into(), true);
    }

    /// Takes the folder at `path` away, as another program or an unmounted drive would.
    pub fn drop_folder(&self, path: &std::path::Path) {
        self.lock().folders.remove(path);
    }

    pub fn fill_disk(&self) {
        self.lock().is_full = true;
    }

    pub fn free_disk(&self) {
        self.lock().is_full = false;
    }

    /// Makes the first `exists` call on `path` wait for a second one, so a
    /// test can hold two checks of one name in flight; the test ends the
    /// wait with [`MemoryStorage::release_rendezvous`] when none will come.
    #[must_use]
    pub fn with_exists_rendezvous(self, path: impl Into<PathBuf>) -> Self {
        self.meeting.set(path.into());
        self
    }

    pub fn rendezvous_arrivals(&self) -> usize {
        self.meeting.arrivals()
    }

    pub async fn rendezvous_held(&self) {
        self.meeting.held().await;
    }

    pub fn release_rendezvous(&self) {
        self.meeting.release();
    }

    /// A failed finalize or discard keeps the part.
    pub fn fail_next(&self, operation: &'static str) {
        self.fail_next_with(operation, StorageErrorKind::Other);
    }

    pub fn fail_next_with(&self, operation: &'static str, kind: StorageErrorKind) {
        self.lock().failing = Some((operation, kind));
    }

    /// Lets the next `passing` calls of `operation` through, then fails
    /// every later one with `Other`, as a disk that stops taking them does.
    pub fn fail_after(&self, operation: &'static str, passing: usize) {
        self.lock().failing_after = Some((operation, passing));
    }

    pub fn hold_next_trash(&self) {
        self.trash_gate.set();
    }

    pub fn hold_trash_after(&self, passing: usize) {
        self.trash_gate.set_after(passing);
    }

    pub async fn trash_held(&self) {
        self.trash_gate.reached().await;
    }

    pub fn release_trash(&self) {
        self.trash_gate.open();
    }

    pub fn hold_next_restore(&self) {
        self.restore_gate.set();
    }

    pub async fn restore_held(&self) {
        self.restore_gate.reached().await;
    }

    pub fn release_restore(&self) {
        self.restore_gate.open();
    }

    pub fn hold_next_finalize(&self) {
        self.finalize_gate.set();
    }

    pub async fn finalize_held(&self) {
        self.finalize_gate.reached().await;
    }

    pub fn release_finalize(&self) {
        self.finalize_gate.open();
    }

    /// Makes the Trash one that gives nothing back, as on macOS.
    #[must_use]
    pub fn with_final_trash(self) -> Self {
        self.lock().trash.is_final = true;
        self
    }
}
