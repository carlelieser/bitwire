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

pub struct WatchedStorage {
    inner: Arc<dyn StoragePort>,
    accesses: Mutex<Vec<Access>>,
    calls: AtomicUsize,
    waiting: AtomicUsize,
    is_failing: AtomicBool,
    is_flush_failing: AtomicBool,
    held: watch::Sender<Hold>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    Write(PartHandle, Range<u64>),
    Flush(PartHandle),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    None,
    All,
    Below(PartHandle, u64),
    Flushes(PartHandle),
}

impl Hold {
    fn holds(self, part: &PartHandle, offset: u64) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Below(held, end) => held == *part && offset < end,
            Self::Flushes(_) => false,
        }
    }

    fn holds_flush(self, part: &PartHandle) -> bool {
        self == Self::Flushes(*part)
    }
}

impl WatchedStorage {
    pub fn new(inner: Arc<dyn StoragePort>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            accesses: Mutex::new(Vec::new()),
            calls: AtomicUsize::new(0),
            waiting: AtomicUsize::new(0),
            is_failing: AtomicBool::new(false),
            is_flush_failing: AtomicBool::new(false),
            held: watch::Sender::new(Hold::None),
        })
    }

    pub fn writes(&self) -> Vec<(PartHandle, Range<u64>)> {
        let accesses = self.accesses();
        let writes = accesses.into_iter().filter_map(|access| match access {
            Access::Write(part, range) => Some((part, range)),
            Access::Flush(_) => None,
        });
        writes.collect()
    }

    pub fn accesses(&self) -> Vec<Access> {
        self.lock().clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Access>> {
        self.accesses.lock().expect("accesses lock")
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    pub fn fail_writes(&self) {
        self.is_failing.store(true, Ordering::SeqCst);
    }

    /// Makes every later flush fail, as a disk that went away does.
    pub fn fail_flushes(&self) {
        self.is_flush_failing.store(true, Ordering::SeqCst);
    }

    pub fn hold(&self) {
        self.held.send_replace(Hold::All);
    }

    /// Makes writes to `part` that start below `end` wait until
    /// [`WatchedStorage::release`], as a part store's header writes do.
    pub fn hold_below(&self, part: PartHandle, end: u64) {
        self.held.send_replace(Hold::Below(part, end));
    }

    pub fn hold_flushes(&self, part: PartHandle) {
        self.held.send_replace(Hold::Flushes(part));
    }

    pub fn release(&self) {
        self.held.send_replace(Hold::None);
    }
}

/// One write or flush counted as waiting while it is held, dropped or
/// not.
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

    async fn create_part(&self, file: &Beneath, head: Bytes) -> Result<PartHandle, StorageError> {
        self.inner.create_part(file, head).await
    }

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let waiting = Waiting::new(&self.waiting);
        let mut held = self.held.subscribe();
        let _ = held.wait_for(|hold| !hold.holds(part, offset)).await;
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
        self.lock().push(Access::Write(*part, range));
        Ok(())
    }

    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.read_at(part, range).await
    }

    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError> {
        let is_held = self.held.borrow().holds_flush(part);
        let waiting = is_held.then(|| Waiting::new(&self.waiting));
        let mut held = self.held.subscribe();
        let _ = held.wait_for(|hold| !hold.holds_flush(part)).await;
        drop(waiting);
        if self.is_flush_failing.load(Ordering::SeqCst) {
            return Err(StorageError {
                kind: StorageErrorKind::Other,
                operation: "flush",
                path: None,
                message: "the disk went away".to_owned(),
            });
        }
        self.inner.flush(part).await?;
        self.lock().push(Access::Flush(*part));
        Ok(())
    }

    async fn size(&self, part: &PartHandle) -> Result<u64, StorageError> {
        self.inner.size(part).await
    }

    async fn close(&self, part: PartHandle) -> Result<(), StorageError> {
        self.inner.close(part).await
    }

    async fn finalize(
        &self,
        part: PartHandle,
        policy: ConflictPolicy,
        origin: bw_core::ports::OriginMark,
    ) -> Result<FinalPath, StorageError> {
        self.inner.finalize(part, policy, origin).await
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

    async fn remove_dir_if_empty(&self, folder: &Path) -> Result<(), StorageError> {
        self.inner.remove_dir_if_empty(folder).await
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
