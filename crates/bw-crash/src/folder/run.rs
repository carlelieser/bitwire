//! What this process wrote, and holds, in each folder of reports: written
//! one report at a time, so no thread removes a report another is writing.

use std::cell::Cell;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use bw_core::time::Timestamp;

use super::lock::RunLock;
use super::saved::Saved;

/// The most reports not known to be fatal that a run writes in a folder;
/// past it, a panic's report is only counted. A fatal one is written past
/// it all the same (A-125).
pub const NOT_FATAL_PER_RUN: usize = 10;

static WRITING: Mutex<Run> = Mutex::new(Run {
    next: 0,
    held: Vec::new(),
});

thread_local! {
    /// Whether this thread is writing a report: a panic raised meanwhile
    /// writes none, rather than wait for the lock its own thread holds.
    static IS_WRITING_HERE: Cell<bool> = const { Cell::new(false) };
}

/// This process's writing.
pub(super) struct Run {
    /// The counter of the next name this process takes.
    pub(super) next: u64,
    /// The folders it holds its run's lock in.
    pub(super) held: Vec<Held>,
}

/// A folder this process holds its run's lock in, and what it wrote there.
pub(super) struct Held {
    pub(super) folder: PathBuf,
    pub(super) lock: RunLock,
    /// Open for as long as the process runs: the lock is the file's.
    _file: File,
    written: Vec<Saved>,
    /// The reports written not known to be fatal.
    not_fatal: usize,
    /// The reports past [`NOT_FATAL_PER_RUN`], counted and not written.
    pub(super) not_written: u64,
}

impl Run {
    /// This process's writing, once no other thread writes.
    pub(super) fn now() -> MutexGuard<'static, Self> {
        WRITING.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn held(&self, folder: &Path) -> Option<&Held> {
        self.held.iter().find(|held| held.folder == folder)
    }
}

impl Held {
    pub(super) fn new(folder: PathBuf, lock: RunLock, file: File) -> Self {
        Self {
            folder,
            lock,
            _file: file,
            written: Vec::new(),
            not_fatal: 0,
            not_written: 0,
        }
    }

    pub(super) fn wrote(&self, name: &str) -> bool {
        self.written.iter().any(|saved| saved.name() == name)
    }

    pub(super) fn wrote_at(&self, time: Timestamp) -> bool {
        self.written.iter().any(|saved| saved.time == time)
    }

    /// Counts a report not known to be fatal as not written when this run
    /// is past its cap; whether it was.
    pub(super) fn count_if_capped(&mut self) -> bool {
        let is_capped = self.not_fatal >= NOT_FATAL_PER_RUN;
        if is_capped {
            self.not_written += 1;
        }
        is_capped
    }

    /// Gives back this run's lock, removing its file first: the run is over.
    pub(super) fn release(self) {
        drop(fs::remove_file(self.folder.join(self.lock.name())));
    }

    pub(super) fn add(&mut self, saved: Saved, fatal: bool) {
        self.written.push(saved);
        if !fatal {
            self.not_fatal += 1;
        }
    }
}

/// This thread's turn at writing a report: none while it writes one.
pub(super) struct WritingHere;

impl WritingHere {
    pub(super) fn enter() -> Option<Self> {
        (!IS_WRITING_HERE.replace(true)).then_some(Self)
    }
}

impl Drop for WritingHere {
    fn drop(&mut self) {
        IS_WRITING_HERE.set(false);
    }
}
