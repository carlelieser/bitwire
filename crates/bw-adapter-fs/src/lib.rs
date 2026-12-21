//! StoragePort adapter for the local filesystem.
//!
//! A part file lives beside its target as `<name>.bwpart`, so finalize is a
//! same-filesystem move and a restarted engine reopens the same part.
//! Writes are queued to a pool of writer threads; every other operation on
//! a part waits for its queue to drain first.

mod allocate;
mod finalize;
mod folder;
mod io;
#[cfg(test)]
mod movers;
mod noreplace;
mod relocate;
mod space;
mod trash;
mod writer;

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, PartHandle, TargetPath};
use bw_core::ports::{FreeSpace, Preallocate, StorageError, StorageErrorKind, StoragePort};
use bytes::Bytes;

use crate::io::{storage_error, unknown_part};
use crate::noreplace::Mover;
use crate::trash::Trash;
use crate::writer::{Pool, Queue};

const PART_EXTENSION: &str = "bwpart";

/// Part files on the local filesystem.
#[derive(Debug)]
pub struct FsStorage {
    next_part: AtomicU64,
    parts: Mutex<HashMap<u64, Arc<OpenPart>>>,
    writers: Pool,
    trash: Trash,
    mover: Mover,
}

/// How [`FsStorage`] writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FsOptions {
    /// Writer threads shared by every part.
    pub writer_threads: usize,
}

impl Default for FsOptions {
    fn default() -> Self {
        Self { writer_threads: 2 }
    }
}

#[derive(Debug)]
struct OpenPart {
    target: PathBuf,
    queue: Arc<Queue>,
}

impl Default for FsStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl FsStorage {
    pub fn new() -> Self {
        Self::with_options(FsOptions::default())
    }

    pub fn with_options(options: FsOptions) -> Self {
        Self {
            next_part: AtomicU64::new(0),
            parts: Mutex::default(),
            writers: Pool::new(options.writer_threads),
            trash: Trash::System,
            mover: Mover::Native,
        }
    }

    /// Finalizes with `mover` instead of trying each in turn.
    #[cfg(test)]
    fn with_mover(mut self, mover: Mover) -> Self {
        self.mover = mover;
        self
    }

    /// Moves trashed files to `folder`, on the same volume, instead of the
    /// system's Trash.
    #[must_use]
    pub fn with_trash_folder(mut self, folder: PathBuf) -> Self {
        self.trash = Trash::Folder(folder);
        self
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
fn open_part(target: &Path, size: Option<u64>, preallocate: Preallocate) -> Result<OpenPart, StorageError> {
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
        allocate::reserve(&file, size, preallocate).map_err(failed)?;
    }
    Ok(OpenPart {
        target: target.to_owned(),
        queue: Arc::new(Queue::new(path, file)),
    })
}

fn read_range(part: &Queue, range: Range<u64>) -> Result<Bytes, StorageError> {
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
    async fn prepare(
        &self,
        target: &TargetPath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        let target = target.as_path().to_owned();
        if self.is_open(&target) {
            return Err(StorageError {
                kind: StorageErrorKind::AlreadyExists,
                operation: "prepare",
                path: Some(part_path(&target)),
                message: "another open part already writes to this target".to_owned(),
            });
        }
        let part = blocking("prepare", move || open_part(&target, size, preallocate)).await?;
        let id = self.next_part.fetch_add(1, Ordering::Relaxed) + 1;
        self.lock().insert(id, Arc::new(part));
        Ok(PartHandle::new(id))
    }

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        let part = self.get(part, "write_at")?;
        self.writers.write(&part.queue, offset, data).await
    }

    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError> {
        let queue = Arc::clone(&self.get(part, "read_at")?.queue);
        queue.drain().await?;
        blocking("read_at", move || read_range(&queue, range)).await
    }

    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError> {
        let queue = Arc::clone(&self.get(part, "flush")?.queue);
        queue.drain().await?;
        blocking("flush", move || {
            queue
                .file
                .sync_data()
                .map_err(|error| storage_error("flush", &queue.path, &error))
        })
        .await
    }

    /// Writes what is queued, then lets go of the part.
    async fn close(&self, handle: PartHandle) -> Result<(), StorageError> {
        self.take(handle, "close")?.queue.drain().await
    }

    /// Releases the handle either way; a part that could not be placed stays
    /// on disk, and `prepare` reopens it.
    async fn finalize(&self, handle: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError> {
        let part = self.take(handle, "finalize")?;
        part.queue.drain().await?;
        let mover = self.mover;
        let placed = blocking("finalize", move || {
            mover
                .place(&part.queue.path, &part.target, policy)
                .map_err(|error| storage_error("finalize", &part.target, &error))
        })
        .await?;
        Ok(FinalPath::new(placed))
    }

    async fn discard(&self, handle: PartHandle) -> Result<(), StorageError> {
        let queue = Arc::clone(&self.take(handle, "discard")?.queue);
        queue.forget();
        // A write already underway may fail as the file goes; that is moot.
        let _ = queue.drain().await;
        blocking("discard", move || {
            std::fs::remove_file(&queue.path).map_err(|error| storage_error("discard", &queue.path, &error))
        })
        .await
    }

    async fn relocate(&self, from: &TargetPath, to: &TargetPath) -> Result<(), StorageError> {
        let (from, to) = (from.as_path().to_owned(), to.as_path().to_owned());
        if self.is_open(&from) || self.is_open(&to) {
            return Err(relocate::taken(&to, "a part of this file is open"));
        }
        blocking("relocate", move || relocate::move_part(&from, &to)).await
    }

    async fn trash(&self, file: &TargetPath) -> Result<(), StorageError> {
        let (trash, file) = (self.trash.clone(), file.as_path().to_owned());
        blocking("trash", move || trash.take(&file)).await
    }

    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError> {
        let file = file.as_path().to_owned();
        blocking("exists", move || {
            file.try_exists()
                .map_err(|error| storage_error("exists", &file, &error))
        })
        .await
    }

    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError> {
        let folder = folder.to_owned();
        blocking("check_folder", move || folder::check(&folder)).await
    }

    async fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError> {
        let folder = folder.to_owned();
        blocking("free_space", move || space::of(&folder)).await
    }
}
