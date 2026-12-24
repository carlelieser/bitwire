use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath};
use bw_core::ports::{
    Beneath, FinishedFile, FreeSpace, Preallocate, StorageError, StorageErrorKind, StoragePort, Trashed,
};
use bytes::Bytes;

mod beneath;
mod create;
mod finished;
mod gate;
mod inspect;
mod journal;
mod meeting;
mod rules;
mod setup;
mod trash_bin;

use gate::Gate;
pub use journal::StorageOp;
use meeting::Meeting;
use rules::{error, to_index, unknown};
use trash_bin::TrashBin;

/// Part files and finalized files held in memory.
#[derive(Debug, Default)]
pub struct MemoryStorage {
    state: Mutex<State>,
    meeting: Meeting,
    trash_gate: Gate,
    restore_gate: Gate,
    finalize_gate: Gate,
}

#[derive(Debug, Default)]
struct State {
    next_part: u64,
    parts: HashMap<u64, Part>,
    files: HashMap<PathBuf, Vec<u8>>,
    /// Links by where each is, to what it points.
    links: HashMap<PathBuf, PathBuf>,
    /// The identity each file got when it was last put: the count of puts.
    identities: HashMap<PathBuf, u64>,
    puts: u64,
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
    failing: Option<(&'static str, StorageErrorKind)>,
    /// What the storage did, in order.
    ops: Vec<StorageOp>,
}

#[derive(Debug)]
struct Part {
    target: PathBuf,
    data: Vec<u8>,
    /// The bytes as the last flush left them, which a crash keeps.
    flushed: Vec<u8>,
    /// Another handle discarded the target: as on a disk, this one still
    /// takes writes, and its bytes go nowhere once it closes.
    is_unlinked: bool,
    is_finished: bool,
}

impl MemoryStorage {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("storage lock")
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
        let path = target.as_path();
        let folder = path.parent().unwrap_or(path);
        let refused = match state.folder(folder) {
            Some(false) => Err(error(StorageErrorKind::PermissionDenied, "prepare", Some(path))),
            _ => state.fail_if_asked("prepare", path),
        };
        state.note("prepare", path, &refused);
        refused?;
        state.next_part += 1;
        let id = state.next_part;
        let data = state.closed.remove(target.as_path()).unwrap_or_default();
        let part = Part {
            target: target.as_path().to_owned(),
            flushed: data.clone(),
            data,
            is_unlinked: false,
            is_finished: false,
        };
        state.parts.insert(id, part);
        Ok(PartHandle::new(id))
    }

    async fn prepare_beneath(
        &self,
        file: &Beneath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        let target = self.lock().resolve_beneath(file, "prepare_beneath")?;
        self.prepare(&target, size, preallocate).await
    }

    async fn create_part(&self, file: &Beneath, head: Bytes) -> Result<PartHandle, StorageError> {
        let mut state = self.lock();
        let target = state.resolve_beneath(file, "create_part")?;
        state.create_part(target.as_path(), &head)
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
        let target = part.target.clone();
        state.note_write(&target, data.len());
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
        let mut state = self.lock();
        let part = state.part(part, "flush")?;
        part.flushed.clone_from(&part.data);
        Ok(())
    }

    async fn size(&self, part: &PartHandle) -> Result<u64, StorageError> {
        let mut state = self.lock();
        Ok(state.part(part, "size")?.data.len() as u64)
    }

    async fn close(&self, part: PartHandle) -> Result<(), StorageError> {
        let mut state = self.lock();
        let part = state.parts.remove(&part.id()).ok_or_else(|| unknown("close"))?;
        state.note("close", &part.target, &Ok::<(), StorageError>(()));
        if !part.is_unlinked && !part.is_finished {
            state.closed.insert(part.target, part.data);
        }
        Ok(())
    }

    async fn finalize(&self, part: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError> {
        self.finalize_gate.pass().await;
        let mut state = self.lock();
        state.refuse_finished(&part, "finalize")?;
        let target = state.part(&part, "finalize")?.target.clone();
        let part = state.parts.remove(&part.id()).expect("part checked above");
        let destination = state
            .fail_if_asked("finalize", &target)
            .and_then(|()| state.linked(&part, &target))
            .and_then(|()| state.destination(&target, policy));
        match destination {
            Ok(destination) => {
                state.note_placed(&target, &destination);
                state.put_file(destination.clone(), part.data);
                Ok(FinalPath::new(destination))
            }
            Err(refused) => {
                let refused = Err(refused);
                state.note("finalize", &target, &refused);
                if !part.is_unlinked {
                    state.closed.insert(target, part.data);
                }
                refused
            }
        }
    }

    async fn relocate(&self, from: &TargetPath, to: &TargetPath) -> Result<(), StorageError> {
        let mut state = self.lock();
        let (from, to) = (from.as_path(), to.as_path());
        let is_open = state
            .parts
            .values()
            .any(|part| !part.is_unlinked && (part.target == from || part.target == to));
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
        let part = state.parts.remove(&part.id()).ok_or_else(|| unknown("discard"))?;
        let refused = state.fail_if_asked("discard", &part.target);
        state.note("discard", &part.target, &refused);
        // A part the disk says is not there is gone, as it is on a real disk.
        let is_kept = refused
            .as_ref()
            .is_err_and(|error| error.kind != StorageErrorKind::NotFound);
        if is_kept {
            state.closed.insert(part.target, part.data);
        } else {
            state.unlink(&part.target);
        }
        refused
    }

    async fn part_size(&self, target: &TargetPath) -> Result<Option<u64>, StorageError> {
        let mut state = self.lock();
        let path = target.as_path();
        let refused = state.fail_if_asked("part_size", path);
        state.note("part_size", path, &refused);
        refused?;
        // A finished file opened for reading is no part.
        let is_part = |part: &&Part| !(part.is_unlinked || part.is_finished) && part.target == path;
        let open = state.parts.values().find(is_part);
        let data = open.map(|part| &part.data).or_else(|| state.closed.get(path));
        // A link at the part's name counts as one, as the fs adapter says.
        let is_linked = state.links.contains_key(&target.part_path());
        Ok(data.map(|data| data.len() as u64).or(is_linked.then_some(0)))
    }

    async fn trash(&self, file: &TargetPath) -> Result<Trashed, StorageError> {
        self.trash_gate.pass().await;
        let mut state = self.lock();
        let path = file.as_path();
        let trashed = state.trash_now(path);
        state.note("trash", path, &trashed);
        trashed
    }

    async fn restore(&self, trashed: &str, file: &TargetPath) -> Result<(), StorageError> {
        self.restore_gate.pass().await;
        let mut state = self.lock();
        let path = file.as_path();
        let restored = state.untrash_now(trashed, path);
        state.note("restore", path, &restored);
        restored
    }

    async fn open_finished(&self, folder: &Path, placed: &str) -> Result<FinishedFile, StorageError> {
        self.lock().open_finished(folder, placed)
    }

    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.meeting.meet(file.as_path()).await;
        let state = self.lock();
        let path = file.as_path();
        let is_linked = state.links.contains_key(path);
        Ok(is_linked || state.file_key(path).is_some() || state.folder(path).is_some())
    }

    async fn is_folder(&self, file: &TargetPath) -> Result<bool, StorageError> {
        // A link is not followed, so a link to a folder is not one.
        let state = self.lock();
        let is_linked = state.links.contains_key(file.as_path());
        Ok(!is_linked && state.folder(file.as_path()).is_some())
    }

    async fn name_folding(&self, folder: &Path) -> Result<NameFolding, StorageError> {
        let mut state = self.lock();
        state.fail_if_asked("name_folding", folder)?;
        Ok(state.folding)
    }

    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError> {
        self.lock().check_folder(folder)
    }

    async fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError> {
        self.lock().free_space(folder)
    }
}
