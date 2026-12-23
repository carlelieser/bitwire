//! What the in-memory storage did, in order: the record a test checks the
//! engine's work on disk against.

use std::path::{Path, PathBuf};

use bw_core::ports::{StorageError, StorageErrorKind};

use super::{MemoryStorage, State};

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
    pub(super) fn note<T>(&mut self, operation: &'static str, path: &Path, outcome: &Result<T, StorageError>) {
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
}
