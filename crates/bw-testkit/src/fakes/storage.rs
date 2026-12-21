use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, PartHandle, TargetPath, numbered};
use bw_core::ports::{FreeSpace, Preallocate, StorageError, StorageErrorKind, StoragePort};
use bytes::Bytes;
use tokio::sync::Notify;

/// Part files and finalized files held in memory.
#[derive(Debug, Default)]
pub struct MemoryStorage {
    state: Mutex<State>,
    meeting: Meeting,
}

/// Holds the first `exists` call on a path until a second arrives.
#[derive(Debug, Default)]
struct Meeting {
    at: Mutex<Option<(PathBuf, Duration)>>,
    arrivals: AtomicUsize,
    notify: Notify,
}

#[derive(Debug, Default)]
struct State {
    next_part: u64,
    parts: HashMap<u64, Part>,
    files: HashMap<PathBuf, Vec<u8>>,
    /// Bytes of closed parts by target, picked up by the next `prepare`.
    closed: HashMap<PathBuf, Vec<u8>>,
    /// Trashed files by the path they had.
    trashed: HashMap<PathBuf, Vec<u8>>,
    /// Folders that exist, and whether files can be created in each.
    folders: HashMap<PathBuf, bool>,
    /// What each folder's volume has left; a folder without an entry has plenty.
    spaces: HashMap<PathBuf, FreeSpace>,
    /// Whether every write fails for lack of space.
    is_full: bool,
}

#[derive(Debug)]
struct Part {
    target: PathBuf,
    data: Vec<u8>,
}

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

    /// Makes every later write fail with `NoSpace`.
    pub fn fill_disk(&self) {
        self.lock().is_full = true;
    }

    /// Lets writes succeed again.
    pub fn free_disk(&self) {
        self.lock().is_full = false;
    }

    /// Makes the first `exists` call on `path` wait up to `wait` for a
    /// second one, so a test can hold two checks of one name in flight.
    #[must_use]
    pub fn with_exists_rendezvous(self, path: impl Into<PathBuf>, wait: Duration) -> Self {
        *self.meeting.at.lock().expect("meeting lock") = Some((path.into(), wait));
        self
    }

    /// How many `exists` calls on the rendezvous path have started.
    pub fn rendezvous_arrivals(&self) -> usize {
        self.meeting.arrivals.load(Ordering::SeqCst)
    }

    async fn meet(&self, file: &Path) {
        let wait = match &*self.meeting.at.lock().expect("meeting lock") {
            Some((path, wait)) if path == file => *wait,
            _ => return,
        };
        match self.meeting.arrivals.fetch_add(1, Ordering::SeqCst) {
            0 => drop(tokio::time::timeout(wait, self.meeting.notify.notified()).await),
            1 => self.meeting.notify.notify_one(),
            _ => {}
        }
    }

    /// The contents of a finalized file.
    pub fn file(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().files.get(path).cloned()
    }

    /// The contents of a file moved to the Trash from `path`.
    pub fn trashed(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().trashed.get(path).cloned()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("storage lock")
    }
}

fn error(kind: StorageErrorKind, operation: &'static str, path: Option<&Path>) -> StorageError {
    StorageError {
        kind,
        operation,
        path: path.map(Path::to_owned),
        message: format!("{kind:?}"),
    }
}

fn unknown(operation: &'static str) -> StorageError {
    error(StorageErrorKind::UnknownPart, operation, None)
}

fn to_index(offset: u64) -> usize {
    usize::try_from(offset).expect("in-memory offsets fit in usize")
}

impl State {
    fn part(&mut self, part: &PartHandle, operation: &'static str) -> Result<&mut Part, StorageError> {
        self.parts.get_mut(&part.id()).ok_or_else(|| unknown(operation))
    }

    /// Where finalize puts `target` under `policy`, or why it cannot.
    fn destination(&self, target: &Path, policy: ConflictPolicy) -> Result<PathBuf, StorageError> {
        if !self.files.contains_key(target) || policy == ConflictPolicy::Overwrite {
            return Ok(target.to_owned());
        }
        if policy != ConflictPolicy::Rename {
            return Err(error(StorageErrorKind::AlreadyExists, "finalize", Some(target)));
        }
        let free = (1..)
            .map(|n| numbered(target, n))
            .find(|path| !self.files.contains_key(path));
        Ok(free.expect("some numbered name is free"))
    }
}

#[async_trait]
impl StoragePort for MemoryStorage {
    async fn prepare(
        &self,
        target: &TargetPath,
        _size: Option<u64>,
        _preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        let mut state = self.lock();
        state.next_part += 1;
        let id = state.next_part;
        let data = state.closed.remove(target.as_path()).unwrap_or_default();
        let part = Part {
            target: target.as_path().to_owned(),
            data,
        };
        state.parts.insert(id, part);
        Ok(PartHandle::new(id))
    }

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        let mut state = self.lock();
        if state.is_full {
            return Err(error(StorageErrorKind::NoSpace, "write_at", None));
        }
        let part = state.part(part, "write_at")?;
        let start = to_index(offset);
        let end = start + data.len();
        if part.data.len() < end {
            part.data.resize(end, 0);
        }
        part.data[start..end].copy_from_slice(&data);
        Ok(())
    }

    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError> {
        let mut state = self.lock();
        let part = state.part(part, "read_at")?;
        let bytes = part.data.get(to_index(range.start)..to_index(range.end));
        let bytes = bytes.ok_or_else(|| error(StorageErrorKind::Other, "read_at", Some(&part.target)))?;
        Ok(Bytes::copy_from_slice(bytes))
    }

    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError> {
        self.lock().part(part, "flush").map(|_| ())
    }

    async fn close(&self, part: PartHandle) -> Result<(), StorageError> {
        let mut state = self.lock();
        let part = state.parts.remove(&part.id()).ok_or_else(|| unknown("close"))?;
        state.closed.insert(part.target, part.data);
        Ok(())
    }

    async fn finalize(&self, part: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError> {
        let mut state = self.lock();
        let target = state.part(&part, "finalize")?.target.clone();
        let destination = state.destination(&target, policy)?;
        let part = state.parts.remove(&part.id()).expect("part checked above");
        state.files.insert(destination.clone(), part.data);
        Ok(FinalPath::new(destination))
    }

    async fn relocate(&self, from: &TargetPath, to: &TargetPath) -> Result<(), StorageError> {
        let mut state = self.lock();
        let (from, to) = (from.as_path(), to.as_path());
        let is_open = state
            .parts
            .values()
            .any(|part| part.target == from || part.target == to);
        let is_taken = state.closed.contains_key(to) || state.files.contains_key(to);
        if is_open || is_taken {
            return Err(error(StorageErrorKind::AlreadyExists, "relocate", Some(to)));
        }
        if let Some(data) = state.closed.remove(from) {
            state.closed.insert(to.to_owned(), data);
        }
        Ok(())
    }

    async fn discard(&self, part: PartHandle) -> Result<(), StorageError> {
        self.lock()
            .parts
            .remove(&part.id())
            .map(|_| ())
            .ok_or_else(|| unknown("discard"))
    }

    async fn trash(&self, file: &TargetPath) -> Result<(), StorageError> {
        let mut state = self.lock();
        let path = file.as_path();
        let data = state.files.remove(path);
        let data = data.ok_or_else(|| error(StorageErrorKind::NotFound, "trash", Some(path)))?;
        state.trashed.insert(path.to_owned(), data);
        Ok(())
    }

    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.meet(file.as_path()).await;
        Ok(self.lock().files.contains_key(file.as_path()))
    }

    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError> {
        match self.lock().folders.get(folder) {
            None => Err(error(StorageErrorKind::NotFound, "check_folder", Some(folder))),
            Some(false) => Err(error(
                StorageErrorKind::PermissionDenied,
                "check_folder",
                Some(folder),
            )),
            Some(true) => Ok(()),
        }
    }

    async fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError> {
        let state = self.lock();
        if let Some(space) = state.spaces.get(folder) {
            return Ok(space.clone());
        }
        if !state.folders.contains_key(folder) {
            return Err(error(StorageErrorKind::NotFound, "free_space", Some(folder)));
        }
        Ok(FreeSpace {
            volume: "Memory".to_owned(),
            available_bytes: u64::MAX,
        })
    }
}
