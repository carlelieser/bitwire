//! What this process wrote, and holds, in each folder of reports, and what
//! it keeps waiting for a folder it has not checked yet: written one report
//! at a time, so no thread removes a report another is writing.

use std::cell::Cell;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use bw_core::time::Timestamp;
use bw_private::CheckedFolder;

use super::KEPT;
use super::lock::RunLock;
use super::saved::Saved;
use crate::Report;

/// The most reports not known to be fatal that a run writes in a folder;
/// past it, a panic's report is only counted. A fatal one is written past
/// it all the same (A-125).
pub const NOT_FATAL_PER_RUN: usize = 10;

/// The most reports a run keeps in memory for a folder it has not checked
/// yet, fatal ones included; past it, each is counted. A fatal panic ends
/// the process, so only a run that catches them comes near it.
const WAITING_AT_MOST: usize = KEPT + NOT_FATAL_PER_RUN;

static WRITING: Mutex<Run> = Mutex::new(Run {
    next: 0,
    held: Vec::new(),
    waiting: Vec::new(),
    is_over: false,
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
    /// The reports kept for folders it has not checked yet.
    pub(super) waiting: Vec<Waiting>,
    /// It ended cleanly: nothing more is written.
    pub(super) is_over: bool,
}

/// A report, and the second it is kept as.
#[derive(Clone)]
pub(super) struct Kept {
    pub(super) report: Report,
    pub(super) at: Timestamp,
}

/// A folder this process holds its run's lock in, and what it wrote there.
pub(super) struct Held {
    pub(super) folder: PathBuf,
    /// The folder, as this process checked it and holds it open.
    pub(super) crashes: CheckedFolder,
    pub(super) lock: RunLock,
    /// Open for as long as the process runs: the lock is the file's.
    _file: File,
    written: Vec<Saved>,
    /// The reports written not known to be fatal.
    not_fatal: usize,
    /// The reports past [`NOT_FATAL_PER_RUN`], counted and not written.
    pub(super) not_written: u64,
}

/// The reports kept for a folder before this process could write there,
/// by the same rules as a run's writing, and held in memory only.
pub(super) struct Waiting {
    pub(super) folder: PathBuf,
    pub(super) reports: Vec<Kept>,
    not_fatal: usize,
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

    pub(super) fn waiting(&self, folder: &Path) -> Option<&Waiting> {
        self.waiting.iter().find(|waiting| waiting.folder == folder)
    }

    /// Keeps `kept` waiting for `folder`.
    pub(super) fn wait(&mut self, folder: &Path, kept: &Kept) {
        let at = self.waiting.iter().position(|waiting| waiting.folder == folder);
        let index = at.unwrap_or_else(|| {
            self.waiting.push(Waiting::new(folder.to_owned()));
            self.waiting.len() - 1
        });
        self.waiting[index].keep(kept);
    }

    pub(super) fn take_waiting(&mut self, folder: &Path) -> Option<Waiting> {
        let at = self.waiting.iter().position(|waiting| waiting.folder == folder)?;
        Some(self.waiting.swap_remove(at))
    }
}

/// What holding a run's lock in a folder takes: the folder, as this process
/// checked it, the lock, and its file, open while the process runs.
pub(super) struct Hold {
    pub(super) crashes: CheckedFolder,
    pub(super) lock: RunLock,
    pub(super) file: File,
}

impl Held {
    pub(super) fn new(folder: PathBuf, hold: Hold) -> Self {
        let Hold { crashes, lock, file } = hold;
        Self {
            folder,
            crashes,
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

    /// Gives back this run's lock, removing its file first: the run is
    /// over. The folder is still held, to prune.
    pub(super) fn release(self) -> CheckedFolder {
        drop(self.crashes.remove_file(self.lock.name()));
        self.crashes
    }

    pub(super) fn add(&mut self, saved: Saved, fatal: bool) {
        self.written.push(saved);
        if !fatal {
            self.not_fatal += 1;
        }
    }
}

impl Waiting {
    fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            reports: Vec::new(),
            not_fatal: 0,
            not_written: 0,
        }
    }

    /// Keeps `kept` as a write would: one not known to be fatal is counted
    /// past [`NOT_FATAL_PER_RUN`] and left out in a second one has already.
    fn keep(&mut self, kept: &Kept) {
        let is_full = if kept.report.fatal {
            self.reports.len() >= WAITING_AT_MOST
        } else {
            self.not_fatal >= NOT_FATAL_PER_RUN
        };
        if is_full {
            self.not_written += 1;
            return;
        }
        if !kept.report.fatal && self.reports.iter().any(|other| other.at == kept.at) {
            return;
        }
        self.not_fatal += usize::from(!kept.report.fatal);
        self.reports.push(kept.clone());
    }

    /// The second of its oldest report.
    pub(super) fn since(&self) -> Option<Timestamp> {
        self.reports.iter().map(|kept| kept.at).min()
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
