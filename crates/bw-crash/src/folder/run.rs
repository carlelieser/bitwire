//! Written one report at a time, so no thread removes a report another is
//! writing.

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

/// A fatal report is written past this all the same.
pub const NOT_FATAL_PER_RUN: usize = 10;

/// A fatal panic ends the process, so only a run that catches panics comes
/// near this.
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

pub(super) struct Run {
    pub(super) next: u64,
    pub(super) held: Vec<Held>,
    pub(super) waiting: Vec<Waiting>,
    pub(super) is_over: bool,
}

#[derive(Clone)]
pub(super) struct Kept {
    pub(super) report: Report,
    pub(super) at: Timestamp,
}

pub(super) struct Held {
    pub(super) folder: PathBuf,
    pub(super) crashes: CheckedFolder,
    pub(super) lock: RunLock,
    /// Open for as long as the process runs: the lock is the file's.
    _file: File,
    written: Vec<Saved>,
    not_fatal: usize,
    pub(super) not_written: u64,
}

pub(super) struct Waiting {
    pub(super) folder: PathBuf,
    pub(super) reports: Vec<Kept>,
    not_fatal: usize,
    pub(super) not_written: u64,
}

impl Run {
    pub(super) fn now() -> MutexGuard<'static, Self> {
        WRITING.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn held(&self, folder: &Path) -> Option<&Held> {
        self.held.iter().find(|held| held.folder == folder)
    }

    pub(super) fn waiting(&self, folder: &Path) -> Option<&Waiting> {
        self.waiting.iter().find(|waiting| waiting.folder == folder)
    }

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

    pub(super) fn count_if_capped(&mut self) -> bool {
        let is_capped = self.not_fatal >= NOT_FATAL_PER_RUN;
        if is_capped {
            self.not_written += 1;
        }
        is_capped
    }

    /// Removes the lock file before giving the lock back; the folder stays
    /// held, to prune.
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

    pub(super) fn since(&self) -> Option<Timestamp> {
        self.reports.iter().map(|kept| kept.at).min()
    }
}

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
