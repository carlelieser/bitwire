use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath, numbered};
use bw_core::ports::{FreeSpace, Preallocate, StorageError, StorageErrorKind, StoragePort, Trashed};
use bytes::Bytes;

mod meeting;
mod setup;
mod trash_bin;

use meeting::Meeting;
use trash_bin::TrashBin;

/// Part files and finalized files held in memory.
#[derive(Debug, Default)]
pub struct MemoryStorage {
    state: Mutex<State>,
    meeting: Meeting,
}

#[derive(Debug, Default)]
struct State {
    next_part: u64,
    parts: HashMap<u64, Part>,
    files: HashMap<PathBuf, Vec<u8>>,
    /// Bytes of closed parts by target, picked up by the next `prepare`.
    closed: HashMap<PathBuf, Vec<u8>>,
    trash: TrashBin,
    /// Folders that exist, and whether files can be created in each.
    folders: HashMap<PathBuf, bool>,
    /// What each folder's volume has left; a folder without an entry has plenty.
    spaces: HashMap<PathBuf, FreeSpace>,
    /// Whether every write fails for lack of space.
    is_full: bool,
    /// How every folder compares names; exact unless a test says otherwise.
    folding: NameFolding,
    /// The operation whose next call fails.
    failing: Option<&'static str>,
}

#[derive(Debug)]
struct Part {
    target: PathBuf,
    data: Vec<u8>,
}

impl MemoryStorage {
    /// The contents of a finalized file.
    pub fn file(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().files.get(path).cloned()
    }

    /// The contents of the file last moved to the Trash from `path`, while
    /// the Trash holds it.
    pub fn trashed(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().trash.newest(path)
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

    /// The stored file whose name `path` is, as the volume compares names.
    fn file_key(&self, path: &Path) -> Option<PathBuf> {
        self.files.keys().find(|held| self.folding.is_same(held, path)).cloned()
    }

    /// Fails `operation` once when the test asked for it.
    fn fail_if_asked(&mut self, operation: &'static str, path: &Path) -> Result<(), StorageError> {
        if self.failing == Some(operation) {
            self.failing = None;
            return Err(error(StorageErrorKind::Other, operation, Some(path)));
        }
        Ok(())
    }

    /// Refuses to trash a folder, or a file in a folder no file can leave.
    fn refuse_trash(&mut self, path: &Path) -> Result<(), StorageError> {
        self.fail_if_asked("trash", path)?;
        if self.folders.contains_key(path) {
            return Err(error(StorageErrorKind::IsFolder, "trash", Some(path)));
        }
        let folder = path.parent().unwrap_or(path);
        if self.folders.get(folder) == Some(&false) {
            return Err(error(StorageErrorKind::PermissionDenied, "trash", Some(path)));
        }
        Ok(())
    }

    /// Where finalize puts `target` under `policy`, or why it cannot.
    fn destination(&self, target: &Path, policy: ConflictPolicy) -> Result<PathBuf, StorageError> {
        if self.file_key(target).is_none() {
            return Ok(target.to_owned());
        }
        if policy != ConflictPolicy::Rename {
            return Err(error(StorageErrorKind::AlreadyExists, "finalize", Some(target)));
        }
        let free = (1..)
            .map(|n| numbered(target, n))
            .find(|path| self.file_key(path).is_none());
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
        let folder = target.as_path().parent().unwrap_or(target.as_path());
        if state.folders.get(folder) == Some(&false) {
            let path = Some(target.as_path());
            return Err(error(StorageErrorKind::PermissionDenied, "prepare", path));
        }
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
        let part = state.parts.remove(&part.id()).expect("part checked above");
        let destination = state
            .fail_if_asked("finalize", &target)
            .and_then(|()| state.destination(&target, policy));
        match destination {
            Ok(destination) => {
                state.files.insert(destination.clone(), part.data);
                Ok(FinalPath::new(destination))
            }
            Err(refused) => {
                state.closed.insert(target, part.data);
                Err(refused)
            }
        }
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

    async fn trash(&self, file: &TargetPath) -> Result<Trashed, StorageError> {
        let mut state = self.lock();
        let path = file.as_path();
        state.refuse_trash(path)?;
        let held = state.file_key(path);
        let data = held.as_ref().and_then(|held| state.files.remove(held));
        let data = data.ok_or_else(|| error(StorageErrorKind::NotFound, "trash", Some(path)))?;
        Ok(state.trash.take(held.as_deref().unwrap_or(path), data))
    }

    async fn restore(&self, trashed: &str, file: &TargetPath) -> Result<(), StorageError> {
        let mut state = self.lock();
        let path = file.as_path();
        if state.files.contains_key(path) {
            return Err(error(StorageErrorKind::AlreadyExists, "restore", Some(path)));
        }
        let held = state.trash.give_back(trashed);
        let data = held.ok_or_else(|| error(StorageErrorKind::NotFound, "restore", Some(path)))?;
        state.files.insert(path.to_owned(), data);
        Ok(())
    }

    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.meeting.meet(file.as_path()).await;
        let state = self.lock();
        let folding = state.folding;
        let mut paths = state.files.keys().chain(state.folders.keys());
        Ok(paths.any(|path| folding.is_same(path, file.as_path())))
    }

    async fn is_folder(&self, file: &TargetPath) -> Result<bool, StorageError> {
        let state = self.lock();
        let folding = state.folding;
        Ok(state.folders.keys().any(|path| folding.is_same(path, file.as_path())))
    }

    async fn name_folding(&self, _folder: &Path) -> Result<NameFolding, StorageError> {
        Ok(self.lock().folding)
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
