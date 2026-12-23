use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath};
use bw_core::ports::{
    FinishedFile, FreeSpace, Preallocate, StorageError, StorageErrorKind, StoragePort, Trashed,
};
use bytes::Bytes;

mod finished;
mod meeting;
mod rules;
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
    is_finished: bool,
}

impl MemoryStorage {
    /// The contents of a finalized file.
    pub fn file(&self, path: &Path) -> Option<Vec<u8>> {
        self.lock().files.get(path).cloned()
    }

    /// The bytes of the part of `target`, open or closed; `None` when it
    /// has none.
    pub fn part(&self, target: &Path) -> Option<Vec<u8>> {
        let state = self.lock();
        let open = state
            .parts
            .values()
            .find(|part| !part.is_finished && part.target == target);
        let open = open.map(|part| part.data.clone());
        open.or_else(|| state.closed.get(target).cloned())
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

    /// Fails `operation` once when the test asked for it.
    fn fail_if_asked(&mut self, operation: &'static str, path: &Path) -> Result<(), StorageError> {
        if self.failing == Some(operation) {
            self.failing = None;
            return Err(error(StorageErrorKind::Other, operation, Some(path)));
        }
        Ok(())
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
        if state.folder(folder) == Some(false) {
            let path = Some(target.as_path());
            return Err(error(StorageErrorKind::PermissionDenied, "prepare", path));
        }
        state.next_part += 1;
        let id = state.next_part;
        let data = state.closed.remove(target.as_path()).unwrap_or_default();
        let part = Part {
            target: target.as_path().to_owned(),
            data,
            is_finished: false,
        };
        state.parts.insert(id, part);
        Ok(PartHandle::new(id))
    }

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        let mut state = self.lock();
        state.refuse_finished(part, "write_at")?;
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
        if !part.is_finished {
            state.closed.insert(part.target, part.data);
        }
        Ok(())
    }

    async fn finalize(&self, part: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError> {
        let mut state = self.lock();
        state.refuse_finished(&part, "finalize")?;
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
        let mut state = self.lock();
        state.refuse_finished(&part, "discard")?;
        state
            .parts
            .remove(&part.id())
            .map(|_| ())
            .ok_or_else(|| unknown("discard"))
    }

    async fn part_size(&self, target: &TargetPath) -> Result<Option<u64>, StorageError> {
        let state = self.lock();
        let path = target.as_path();
        let open = state.parts.values().find(|part| part.target == path);
        let data = open.map(|part| &part.data).or_else(|| state.closed.get(path));
        Ok(data.map(|data| data.len() as u64))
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

    async fn open_finished(&self, folder: &Path, placed: &str) -> Result<FinishedFile, StorageError> {
        self.lock().open_finished(folder, placed)
    }

    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.meeting.meet(file.as_path()).await;
        let state = self.lock();
        let path = file.as_path();
        Ok(state.file_key(path).is_some() || state.folder(path).is_some())
    }

    async fn is_folder(&self, file: &TargetPath) -> Result<bool, StorageError> {
        Ok(self.lock().folder(file.as_path()).is_some())
    }

    async fn name_folding(&self, _folder: &Path) -> Result<NameFolding, StorageError> {
        Ok(self.lock().folding)
    }

    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError> {
        match self.lock().folder(folder) {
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
