//! A storage whose reads from one offset on wait for the test, so a test
//! can hold verification where it is, and which counts the parts let go.

use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath};
use bw_core::ports::{Beneath, FinishedFile, FreeSpace, Preallocate, StorageError, StoragePort, Trashed};
use bw_testkit::fakes::MemoryStorage;
use bytes::Bytes;
use tokio::sync::watch;

/// [`MemoryStorage`] whose reads starting at `from` or later wait until
/// [`HeldReads::release`].
pub struct HeldReads {
    pub inner: Arc<MemoryStorage>,
    from: watch::Sender<u64>,
    /// How many reads wait at the hold now.
    pub waiting: watch::Sender<usize>,
    released: AtomicUsize,
}

impl HeldReads {
    /// Holds no read until [`HeldReads::hold_from`].
    pub fn new(inner: Arc<MemoryStorage>) -> Self {
        Self {
            inner,
            from: watch::Sender::new(u64::MAX),
            waiting: watch::Sender::new(0),
            released: AtomicUsize::new(0),
        }
    }

    pub fn hold_from(&self, offset: u64) {
        self.from.send_replace(offset);
    }

    /// Lets every read through, those waiting and those to come.
    pub fn release(&self) {
        self.from.send_replace(u64::MAX);
    }

    /// How many parts were closed or discarded.
    pub fn released_parts(&self) -> usize {
        self.released.load(Ordering::SeqCst)
    }

    async fn wait_at(&self, offset: u64) {
        let mut from = self.from.subscribe();
        if *from.borrow_and_update() > offset {
            return;
        }
        let _waiting = Waiting::enter(&self.waiting);
        from.wait_for(|from| *from > offset)
            .await
            .expect("the storage outlives its reads");
    }
}

/// Counts a read at the hold for as long as it waits there.
struct Waiting<'a>(&'a watch::Sender<usize>);

impl<'a> Waiting<'a> {
    fn enter(waiting: &'a watch::Sender<usize>) -> Self {
        waiting.send_modify(|count| *count += 1);
        Self(waiting)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count -= 1);
    }
}

#[async_trait]
impl StoragePort for HeldReads {
    async fn prepare(
        &self,
        target: &TargetPath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        self.inner.prepare(target, size, preallocate).await
    }

    async fn prepare_beneath(
        &self,
        file: &Beneath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        self.inner.prepare_beneath(file, size, preallocate).await
    }

    async fn create_part(&self, file: &Beneath, head: Bytes) -> Result<PartHandle, StorageError> {
        self.inner.create_part(file, head).await
    }

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        self.inner.write_at(part, offset, data).await
    }

    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError> {
        self.wait_at(range.start).await;
        self.inner.read_at(part, range).await
    }

    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError> {
        self.inner.flush(part).await
    }

    async fn size(&self, part: &PartHandle) -> Result<u64, StorageError> {
        self.inner.size(part).await
    }

    async fn close(&self, part: PartHandle) -> Result<(), StorageError> {
        self.released.fetch_add(1, Ordering::SeqCst);
        self.inner.close(part).await
    }

    async fn finalize(&self, part: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError> {
        self.inner.finalize(part, policy).await
    }

    async fn discard(&self, part: PartHandle) -> Result<(), StorageError> {
        self.released.fetch_add(1, Ordering::SeqCst);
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

    async fn open_finished(&self, folder: &Path, placed: &str) -> Result<FinishedFile, StorageError> {
        self.inner.open_finished(folder, placed).await
    }
}
