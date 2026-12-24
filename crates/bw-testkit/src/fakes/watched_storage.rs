//! Storage that passes every call to another, records where each write
//! landed, and can hold writes or fail them, or fail flushes: what a swarm
//! session under test is given.

use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath};
use bw_core::ports::{
    Beneath, FinishedFile, FreeSpace, Preallocate, StorageError, StorageErrorKind, StoragePort, Trashed,
};
use bytes::Bytes;
use tokio::sync::watch;

/// Watches the writes and reads made through it.
pub struct WatchedStorage {
    inner: Arc<dyn StoragePort>,
    writes: Mutex<Vec<(PartHandle, Range<u64>)>>,
    calls: AtomicUsize,
    waiting: AtomicUsize,
    is_failing: AtomicBool,
    is_flush_failing: AtomicBool,
    is_held: watch::Sender<bool>,
}

impl WatchedStorage {
    pub fn new(inner: Arc<dyn StoragePort>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            writes: Mutex::new(Vec::new()),
            calls: AtomicUsize::new(0),
            waiting: AtomicUsize::new(0),
            is_failing: AtomicBool::new(false),
            is_flush_failing: AtomicBool::new(false),
            is_held: watch::Sender::new(false),
        })
    }

    /// Every write so far: the part and the bytes it covered.
    pub fn writes(&self) -> Vec<(PartHandle, Range<u64>)> {
        self.writes.lock().expect("writes lock").clone()
    }

    /// How many reads and writes were made through it.
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// How many writes wait for [`WatchedStorage::release`] now.
    pub fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    /// Makes every later write fail for lack of space.
    pub fn fail_writes(&self) {
        self.is_failing.store(true, Ordering::SeqCst);
    }

    /// Makes every later flush fail, as a disk that went away does.
    pub fn fail_flushes(&self) {
        self.is_flush_failing.store(true, Ordering::SeqCst);
    }

    /// Makes writes wait until [`WatchedStorage::release`].
    pub fn hold(&self) {
        self.is_held.send_replace(true);
    }

    pub fn release(&self) {
        self.is_held.send_replace(false);
    }
}

/// One write counted as waiting while it is held, dropped or not.
struct Waiting<'a>(&'a AtomicUsize);

impl<'a> Waiting<'a> {
    fn new(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl StoragePort for WatchedStorage {
    async fn prepare(
        &self,
        target: &TargetPath,
        size: Option<u64>,
        mode: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        self.inner.prepare(target, size, mode).await
    }

    async fn prepare_beneath(
        &self,
        file: &Beneath,
        size: Option<u64>,
        mode: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        self.inner.prepare_beneath(file, size, mode).await
    }

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let waiting = Waiting::new(&self.waiting);
        let _ = self.is_held.subscribe().wait_for(|is_held| !is_held).await;
        drop(waiting);
        if self.is_failing.load(Ordering::SeqCst) {
            return Err(StorageError {
                kind: StorageErrorKind::NoSpace,
                operation: "write_at",
                path: None,
                message: "the disk is full".to_owned(),
            });
        }
        let range = offset..offset + data.len() as u64;
        self.inner.write_at(part, offset, data).await?;
        self.writes.lock().expect("writes lock").push((*part, range));
        Ok(())
    }

    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.read_at(part, range).await
    }

    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError> {
        if self.is_flush_failing.load(Ordering::SeqCst) {
            return Err(StorageError {
                kind: StorageErrorKind::Other,
                operation: "flush",
                path: None,
                message: "the disk went away".to_owned(),
            });
        }
        self.inner.flush(part).await
    }

    async fn close(&self, part: PartHandle) -> Result<(), StorageError> {
        self.inner.close(part).await
    }

    async fn finalize(&self, part: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError> {
        self.inner.finalize(part, policy).await
    }

    async fn discard(&self, part: PartHandle) -> Result<(), StorageError> {
        self.inner.discard(part).await
    }

    async fn relocate(&self, from: &TargetPath, to: &TargetPath) -> Result<(), StorageError> {
        self.inner.relocate(from, to).await
    }

    async fn trash(&self, file: &TargetPath) -> Result<Trashed, StorageError> {
        self.inner.trash(file).await
    }

    async fn restore(&self, trashed: &str, file: &TargetPath) -> Result<(), StorageError> {
        self.inner.restore(trashed, file).await
    }

    async fn open_finished(&self, folder: &Path, placed: &str) -> Result<FinishedFile, StorageError> {
        self.inner.open_finished(folder, placed).await
    }

    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.inner.exists(file).await
    }

    async fn part_size(&self, target: &TargetPath) -> Result<Option<u64>, StorageError> {
        self.inner.part_size(target).await
    }

    async fn is_folder(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.inner.is_folder(file).await
    }

    async fn name_folding(&self, folder: &Path) -> Result<NameFolding, StorageError> {
        self.inner.name_folding(folder).await
    }

    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError> {
        self.inner.check_folder(folder).await
    }

    async fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError> {
        self.inner.free_space(folder).await
    }
}
