//! How a test sets up [`MemoryStorage`]: its folders, their room, and
//! the ways its disk and Trash behave.

use std::path::PathBuf;

use bw_core::path::NameFolding;
use bw_core::ports::FreeSpace;

use super::MemoryStorage;

impl MemoryStorage {
    /// Makes `path` an existing folder that can be written to.
    #[must_use]
    pub fn with_folder(self, path: impl Into<PathBuf>) -> Self {
        self.lock().folders.insert(path.into(), true);
        self
    }

    /// Makes `path` an existing folder that cannot be written to.
    #[must_use]
    pub fn with_read_only_folder(self, path: impl Into<PathBuf>) -> Self {
        self.lock().folders.insert(path.into(), false);
        self
    }

    /// Makes `path` an existing, writable folder on `volume` with `available_bytes` left.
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

    /// Makes every folder compare names as `folding` says, as a volume
    /// that ignores case or normalization does.
    #[must_use]
    pub fn with_name_folding(self, folding: NameFolding) -> Self {
        self.lock().folding = folding;
        self
    }

    /// Puts a finished file at `path`, as another program would.
    pub fn put_file(&self, path: impl Into<PathBuf>, data: &[u8]) {
        self.lock().files.insert(path.into(), data.to_vec());
    }

    /// Makes `path` an existing, writable folder, as another program would.
    pub fn put_folder(&self, path: impl Into<PathBuf>) {
        self.lock().folders.insert(path.into(), true);
    }

    /// Makes every later write fail with `NoSpace`.
    pub fn fill_disk(&self) {
        self.lock().is_full = true;
    }

    /// Lets writes succeed again.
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

    /// How many `exists` calls on the rendezvous path have started.
    pub fn rendezvous_arrivals(&self) -> usize {
        self.meeting.arrivals()
    }

    /// Completes once an `exists` call on the rendezvous path is waiting.
    pub async fn rendezvous_held(&self) {
        self.meeting.held().await;
    }

    /// Lets the waiting `exists` call, and every later one, go on.
    pub fn release_rendezvous(&self) {
        self.meeting.release();
    }

    /// Makes the next `operation` (`trash` or `finalize`) fail with
    /// `Other`, as when a file will not move or the engine stops midway;
    /// a failed finalize keeps the part.
    pub fn fail_next(&self, operation: &'static str) {
        self.lock().failing = Some(operation);
    }

    /// Makes the Trash one that gives nothing back, as on macOS.
    #[must_use]
    pub fn with_final_trash(self) -> Self {
        self.lock().trash.is_final = true;
        self
    }
}
