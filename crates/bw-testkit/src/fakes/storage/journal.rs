//! What the in-memory storage did, in order: the record a test checks the
//! engine's work on disk against.

use std::path::{Path, PathBuf};

use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StorageErrorKind};

use super::{MemoryStorage, Part, State};

/// One operation the storage carried out, or refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageOp {
    /// As the port names it: `prepare`, `write_at`, `close`, `finalize`,
    /// `discard`, `part_size`, `trash`, or `restore`.
    pub operation: &'static str,
    /// The file it was on, or the target of the part it was on.
    pub path: PathBuf,
    /// Where a finalize put the part.
    pub to: Option<PathBuf>,
    /// How many bytes a write wrote.
    pub bytes: u64,
    pub outcome: Result<(), StorageErrorKind>,
}

impl State {
    /// Notes `operation` on `path` as it ended.
    pub(super) fn note<T>(
        &mut self,
        operation: &'static str,
        path: &Path,
        outcome: &Result<T, StorageError>,
    ) {
        self.ops.push(StorageOp {
            operation,
            path: path.to_owned(),
            to: None,
            bytes: 0,
            outcome: outcome.as_ref().map(|_| ()).map_err(|error| error.kind),
        });
    }

    /// Notes a write of `bytes` to the part for `path`.
    pub(super) fn note_write(&mut self, path: &Path, bytes: usize) {
        self.ops.push(StorageOp {
            operation: "write_at",
            path: path.to_owned(),
            to: None,
            bytes: bytes as u64,
            outcome: Ok(()),
        });
    }

    /// Notes that a finalize put the part for `path` at `to`.
    pub(super) fn note_placed(&mut self, path: &Path, to: &Path) {
        self.ops.push(StorageOp {
            operation: "finalize",
            path: path.to_owned(),
            to: Some(to.to_owned()),
            bytes: 0,
            outcome: Ok(()),
        });
    }
}

impl MemoryStorage {
    /// Every operation so far, in the order the storage carried them out.
    pub fn ops(&self) -> Vec<StorageOp> {
        self.lock().ops.clone()
    }

    /// How many operations the storage has carried out so far.
    pub fn op_count(&self) -> usize {
        self.lock().ops.len()
    }

    /// Where every finalized file is; looking is no operation.
    pub fn files(&self) -> Vec<PathBuf> {
        self.lock().files.keys().cloned().collect()
    }

    /// The target of every part, open or closed; looking is no operation.
    pub fn parts(&self) -> Vec<PathBuf> {
        let state = self.lock();
        let open = state.parts.values().filter(|part| !part.is_unlinked);
        let open = open.map(|part| part.target.clone());
        open.chain(state.closed.keys().cloned()).collect()
    }

    /// Closes every open part, as the system does for a process that ends:
    /// each one's bytes stay on disk for the next `prepare` of its target.
    pub fn close_all(&self) {
        let mut state = self.lock();
        let open: Vec<Part> = state.parts.drain().map(|(_, part)| part).collect();
        for part in open.into_iter().filter(|part| !part.is_unlinked) {
            state.closed.insert(part.target, part.data);
        }
    }

    /// The target of the open part `part`; looking is no operation.
    pub fn target_of(&self, part: PartHandle) -> Option<PathBuf> {
        self.lock().parts.get(&part.id()).map(|part| part.target.clone())
    }

    /// Whether the Trash holds a file taken from `path`; looking is no operation.
    pub fn is_in_trash(&self, path: &Path) -> bool {
        self.lock().trash.newest(path).is_some()
    }

    /// How many bytes the part for `path` holds, open or closed, when there
    /// is one; looking is no operation.
    pub fn part_len(&self, path: &Path) -> Option<u64> {
        let state = self.lock();
        let open = state
            .parts
            .values()
            .find(|part| !part.is_unlinked && part.target == path);
        let data = open.map(|part| &part.data).or_else(|| state.closed.get(path));
        data.map(|data| data.len() as u64)
    }
}
