//! The open parts and finished files, by the handle each was issued.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use bw_core::path::PartHandle;
use bw_core::ports::StorageError;

use crate::finished;
use crate::io::unknown_part;
use crate::writer::Queue;

#[derive(Debug)]
pub(crate) struct OpenPart {
    pub(crate) target: PathBuf,
    pub(crate) queue: Arc<Queue>,
    /// A finished file opened to read: never written, moved, or deleted.
    pub(crate) is_finished: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Parts {
    last: AtomicU64,
    open: Mutex<HashMap<u64, Arc<OpenPart>>>,
}

impl Parts {
    /// Keeps `part` under a new handle.
    pub(crate) fn insert(&self, part: OpenPart) -> PartHandle {
        let id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        self.lock().insert(id, Arc::new(part));
        PartHandle::new(id)
    }

    pub(crate) fn get(
        &self,
        part: &PartHandle,
        operation: &'static str,
    ) -> Result<Arc<OpenPart>, StorageError> {
        self.lock()
            .get(&part.id())
            .cloned()
            .ok_or_else(|| unknown_part(operation))
    }

    /// Lets go of the handle.
    pub(crate) fn take(
        &self,
        part: PartHandle,
        operation: &'static str,
    ) -> Result<Arc<OpenPart>, StorageError> {
        self.lock()
            .remove(&part.id())
            .ok_or_else(|| unknown_part(operation))
    }

    /// `take`, but a finished file's handle is refused and kept.
    pub(crate) fn take_part(
        &self,
        part: PartHandle,
        operation: &'static str,
    ) -> Result<Arc<OpenPart>, StorageError> {
        let open = self.get(&part, operation)?;
        if open.is_finished {
            return Err(finished::read_only(operation, &open.target));
        }
        self.take(part, operation)
    }

    pub(crate) fn is_open(&self, target: &Path) -> bool {
        self.lock().values().any(|part| part.target == target)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Arc<OpenPart>>> {
        self.open.lock().expect("part table lock")
    }
}
