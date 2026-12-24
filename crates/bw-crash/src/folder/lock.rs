//! A run's lock in the folder, `run-<pid>-<start>.lock`, `<start>` the
//! second the run started at (UTC): held by the writing process for as
//! long as it runs (A-125), so another process's pruning tells a running
//! process's reports from those of a run that is over. A held lock, not
//! whether the process still runs: an id is used again once its process
//! is gone.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::Path;

use bw_core::time::Timestamp;

use super::saved::{Saved, number};

const PREFIX: &str = "run-";
const EXTENSION: &str = ".lock";

/// How many times a run tries to hold its lock while another process's
/// pruning has it, for the moment that takes, before it gives up.
const TRIES: u32 = 16;

/// The lock of one run of a process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunLock {
    pid: u32,
    start: Timestamp,
    name: String,
}

impl RunLock {
    pub(super) fn new(pid: u32, start: Timestamp) -> Self {
        let seconds = start.0.max(0);
        Self {
            pid,
            start: Timestamp(seconds),
            name: format!("{PREFIX}{pid}-{seconds}{EXTENSION}"),
        }
    }

    /// The lock a file of the folder is, by its name; none for any other.
    fn named(name: &str) -> Option<Self> {
        let rest = name.strip_prefix(PREFIX)?.strip_suffix(EXTENSION)?;
        let (pid, start) = rest.split_once('-')?;
        let lock = Self::new(number(pid)?, Timestamp(number(start)?));
        (lock.name == name).then_some(lock)
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Whether `saved` can be this run's: written by its process, and not
    /// before the run started. A report of an earlier process that had the
    /// same id is older, and is not.
    pub(super) fn covers(&self, saved: &Saved) -> bool {
        saved.pid == self.pid && saved.time >= self.start
    }
}

/// Holds `lock` in `folder`, made there if no file has its name; the lock
/// is the file's, and lasts while the file is open.
pub(super) fn hold(folder: &Path, lock: &RunLock) -> io::Result<File> {
    let path = folder.join(&lock.name);
    for _ in 0..TRIES {
        let file = open(&path, true)?;
        match file.try_lock() {
            // Another's pruning can remove the file before it is held.
            Ok(()) if path.try_exists()? => return Ok(file),
            Ok(()) | Err(TryLockError::WouldBlock) => std::thread::yield_now(),
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "another process holds the run's lock",
    ))
}

/// The runs whose locks among `names` are held, `ours` aside. The lock of
/// a run that is over is removed; one that cannot be opened or tried is
/// taken as held, so its run's reports stay.
pub(super) fn running(folder: &Path, names: &[String], ours: &str) -> Vec<RunLock> {
    names
        .iter()
        .filter(|name| name.as_str() != ours)
        .filter_map(|name| RunLock::named(name))
        .filter(|lock| is_held(&folder.join(&lock.name)))
        .collect()
}

/// Whether the lock at `path` is held; one this process can hold is
/// removed, held until it is gone.
fn is_held(path: &Path) -> bool {
    let file = match open(path, false) {
        Ok(file) => file,
        Err(error) => return error.kind() != io::ErrorKind::NotFound,
    };
    match file.try_lock() {
        Ok(()) => {
            drop(fs::remove_file(path));
            false
        }
        Err(TryLockError::WouldBlock | TryLockError::Error(_)) => true,
    }
}

/// The lock file at `path`, the owner's alone on unix; made when `create`
/// is set and no file has its name.
fn open(path: &Path, create: bool) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(create).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
