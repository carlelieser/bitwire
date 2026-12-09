//! StoragePort adapter for the local filesystem.
//!
//! A part file lives beside its target as `<name>.bwpart`, so finalize is a
//! same-filesystem move and a restarted engine reopens the same part.

mod finalize;
mod io;

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, PartHandle, TargetPath};
use bw_core::ports::{StorageError, StorageErrorKind, StoragePort};
use bytes::Bytes;

use crate::io::{storage_error, unknown_part};

const PART_EXTENSION: &str = "bwpart";

/// Part files on the local filesystem.
#[derive(Debug, Default)]
pub struct FsStorage {
    next_part: AtomicU64,
    parts: Mutex<HashMap<u64, Arc<OpenPart>>>,
}

#[derive(Debug)]
struct OpenPart {
    target: PathBuf,
    path: PathBuf,
    file: File,
}

impl FsStorage {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Arc<OpenPart>>> {
        self.parts.lock().expect("part table lock")
    }

    fn get(&self, part: &PartHandle, operation: &'static str) -> Result<Arc<OpenPart>, StorageError> {
        self.lock()
            .get(&part.id())
            .cloned()
            .ok_or_else(|| unknown_part(operation))
    }

    fn take(&self, part: PartHandle, operation: &'static str) -> Result<Arc<OpenPart>, StorageError> {
        self.lock()
            .remove(&part.id())
            .ok_or_else(|| unknown_part(operation))
    }

    fn is_open(&self, target: &Path) -> bool {
        self.lock().values().any(|part| part.target == target)
    }
}

/// `<target>.bwpart`, in the target's directory.
fn part_path(target: &Path) -> PathBuf {
    let mut name = OsString::from(target.file_name().unwrap_or_default());
    name.push(".");
    name.push(PART_EXTENSION);
    target.with_file_name(name)
}

/// Opens or creates the part file without truncating it, so a resumed job
/// keeps the bytes it already has. Creates a missing download folder.
fn open_part(target: &Path, size: Option<u64>) -> Result<OpenPart, StorageError> {
    let path = part_path(target);
    let failed = |error: std::io::Error| storage_error("prepare", &path, &error);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(failed)?;
    if let Some(size) = size {
        file.set_len(size).map_err(failed)?;
    }
    Ok(OpenPart {
        target: target.to_owned(),
        path,
        file,
    })
}

fn read_range(part: &OpenPart, range: Range<u64>) -> Result<Bytes, StorageError> {
    let length = usize::try_from(range.end.saturating_sub(range.start)).map_err(|_| StorageError {
        kind: StorageErrorKind::Other,
        operation: "read_at",
        path: Some(part.path.clone()),
        message: format!("range {range:?} does not fit in memory"),
    })?;
    let mut buffer = vec![0; length];
    io::read_at(&part.file, range.start, &mut buffer)
        .map_err(|error| storage_error("read_at", &part.path, &error))?;
    Ok(Bytes::from(buffer))
}

/// Runs blocking file work off the async runtime.
async fn blocking<T, Work>(operation: &'static str, work: Work) -> Result<T, StorageError>
where
    T: Send + 'static,
    Work: FnOnce() -> Result<T, StorageError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| StorageError {
            kind: StorageErrorKind::Other,
            operation,
            path: None,
            message: format!("file task did not finish: {error}"),
        })?
}

#[async_trait]
impl StoragePort for FsStorage {
    async fn prepare(&self, target: &TargetPath, size: Option<u64>) -> Result<PartHandle, StorageError> {
        let target = target.as_path().to_owned();
        if self.is_open(&target) {
            return Err(StorageError {
                kind: StorageErrorKind::AlreadyExists,
                operation: "prepare",
                path: Some(part_path(&target)),
                message: "another open part already writes to this target".to_owned(),
            });
        }
        let part = blocking("prepare", move || open_part(&target, size)).await?;
        let id = self.next_part.fetch_add(1, Ordering::Relaxed) + 1;
        self.lock().insert(id, Arc::new(part));
        Ok(PartHandle::new(id))
    }

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        let part = self.get(part, "write_at")?;
        blocking("write_at", move || {
            io::write_at(&part.file, offset, &data)
                .map_err(|error| storage_error("write_at", &part.path, &error))
        })
        .await
    }

    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError> {
        let part = self.get(part, "read_at")?;
        blocking("read_at", move || read_range(&part, range)).await
    }

    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError> {
        let part = self.get(part, "flush")?;
        blocking("flush", move || {
            part.file
                .sync_data()
                .map_err(|error| storage_error("flush", &part.path, &error))
        })
        .await
    }

    async fn close(&self, handle: PartHandle) -> Result<(), StorageError> {
        self.take(handle, "close").map(drop)
    }

    /// Releases the handle either way; a part that could not be placed stays
    /// on disk, and `prepare` reopens it.
    async fn finalize(&self, handle: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError> {
        let part = self.take(handle, "finalize")?;
        let placed = blocking("finalize", move || {
            finalize::place(&part.path, &part.target, policy)
                .map_err(|error| storage_error("finalize", &part.target, &error))
        })
        .await?;
        Ok(FinalPath::new(placed))
    }

    async fn discard(&self, handle: PartHandle) -> Result<(), StorageError> {
        let part = self.take(handle, "discard")?;
        blocking("discard", move || {
            std::fs::remove_file(&part.path).map_err(|error| storage_error("discard", &part.path, &error))
        })
        .await
    }
}
