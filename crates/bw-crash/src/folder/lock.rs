//! A run's lock in the folder, `run-<pid>-<start>.lock`, `<start>` the
//! second the run started at (UTC): held by the writing process for as
//! long as it runs (A-125), so another process's pruning tells a running
//! process's reports from those of a run that is over. A held lock, not
//! whether the process still runs: an id is used again once its process
//! is gone.

use std::fs::{File, TryLockError};
use std::io;

use bw_core::time::Timestamp;
use bw_private::CheckedFolder;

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

/// Holds `lock` in `crashes`, made there if nothing has its name; the lock
/// is the file's, and lasts while the file is open. A link at its name, or
/// another user's file, is refused.
pub(super) fn hold(crashes: &CheckedFolder, lock: &RunLock) -> io::Result<File> {
    let name = lock.name.as_str();
    for _ in 0..TRIES {
        let file = match crashes.open_or_create(name) {
            Ok(file) => file,
            // A name another's pruning left delete-pending, on Windows.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::yield_now();
                continue;
            }
            Err(error) => return Err(error),
        };
        match file.try_lock() {
            // Another's pruning can remove the file before it is held, and
            // on Windows leave its name delete-pending a moment.
            Ok(()) if is_same_file(&file, crashes, name) => return Ok(file),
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
pub(super) fn running(crashes: &CheckedFolder, names: &[String], ours: &str) -> Vec<RunLock> {
    names
        .iter()
        .filter(|name| name.as_str() != ours)
        .filter_map(|name| RunLock::named(name))
        .filter(|lock| is_held(crashes, &lock.name))
        .collect()
}

/// Whether the lock `name` is held; one this process can hold is removed,
/// held until it is gone. A link at its name is taken as held, and left.
fn is_held(crashes: &CheckedFolder, name: &str) -> bool {
    let file = match crashes.open_file(name) {
        Ok(file) => file,
        Err(error) => return error.kind() != io::ErrorKind::NotFound,
    };
    match file.try_lock() {
        Ok(()) => {
            remove_if_named(&file, crashes, name);
            false
        }
        Err(TryLockError::WouldBlock | TryLockError::Error(_)) => true,
    }
}

/// Removes the lock `file` this process holds, only while `name` still
/// names it: another's pruning can remove that file and its process make
/// its lock again under the same name meanwhile.
fn remove_if_named(file: &File, crashes: &CheckedFolder, name: &str) {
    if is_same_file(file, crashes, name) {
        drop(crashes.remove_file(name));
    }
}

/// Whether `name` names the file `file` has open; not when either cannot
/// be told.
fn is_same_file(file: &File, crashes: &CheckedFolder, name: &str) -> bool {
    let named = crashes.open_file(name).ok().and_then(|named| identity(&named));
    named.is_some() && named == identity(file)
}

/// The file's device and inode.
#[cfg(unix)]
fn identity(file: &File) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata().ok()?;
    Some((metadata.dev(), metadata.ino()))
}

/// The file's volume and index, which std does not give on stable.
#[cfg(windows)]
#[allow(unsafe_code, reason = "GetFileInformationByHandle has no safe wrapper")]
fn identity(file: &File) -> Option<(u32, u32, u32)> {
    use std::mem::MaybeUninit;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};

    let mut information = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // SAFETY: the handle is `file`'s own, open while it is borrowed here;
    // the call fills the whole structure when it returns nonzero, and the
    // structure is read only then.
    let information = unsafe {
        if GetFileInformationByHandle(file.as_raw_handle(), information.as_mut_ptr()) == 0 {
            return None;
        }
        information.assume_init()
    };
    let index = (information.nFileIndexHigh, information.nFileIndexLow);
    Some((information.dwVolumeSerialNumber, index.0, index.1))
}

/// No system here tells a file's identity, so no lock is held or removed.
#[cfg(not(any(unix, windows)))]
fn identity(_file: &File) -> Option<()> {
    None
}

// Unix only: on Windows a removed file can keep its name while it is open.
#[cfg(all(test, unix))]
mod tests {
    use std::fs;

    use bw_private::CheckedFolder;

    use super::{is_same_file, remove_if_named};

    const NAME: &str = "run-1-0.lock";

    #[test]
    fn a_lock_made_again_under_its_name_is_not_the_file_held() {
        let dir = owner_only_dir();
        let crashes = CheckedFolder::open(dir.path()).expect("a checked folder");
        let held = crashes.open_or_create(NAME).expect("a lock");
        assert!(is_same_file(&held, &crashes, NAME));

        fs::remove_file(dir.path().join(NAME)).expect("removed by another's pruning");
        let _again = crashes.open_or_create(NAME).expect("made again");

        assert!(!is_same_file(&held, &crashes, NAME));
    }

    #[test]
    fn a_pruner_leaves_a_lock_made_again_under_the_name_of_the_one_it_holds() {
        let dir = owner_only_dir();
        let crashes = CheckedFolder::open(dir.path()).expect("a checked folder");
        let held = crashes.open_or_create(NAME).expect("a lock");
        held.try_lock().expect("held by this pruner");
        fs::remove_file(dir.path().join(NAME)).expect("removed by another's pruning");
        let again = crashes.open_or_create(NAME).expect("made again by its process");
        again.try_lock().expect("held by its process");

        remove_if_named(&held, &crashes, NAME);

        assert!(dir.path().join(NAME).exists(), "the lock made again is left");
    }

    /// A data folder as the engine's start leaves it, owner-only (#553).
    fn owner_only_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        #[cfg(unix)]
        std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .expect("owner-only");
        dir
    }
}
