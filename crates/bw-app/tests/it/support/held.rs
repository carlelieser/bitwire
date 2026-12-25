//! A storage that holds one write and a clock whose long sleeps wait for
//! the test, so a test can order what connections do.

use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath};
use bw_core::ports::{
    Beneath, ClockPort, FinishedFile, FreeSpace, Preallocate, StorageError, StoragePort, Trashed,
};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{Changes, MemoryStorage, PausedClock};
use bytes::Bytes;
use tokio::sync::watch;

/// [`MemoryStorage`] whose first write at `held_at` waits for the release.
pub struct HeldStorage {
    pub inner: Arc<MemoryStorage>,
    held_at: u64,
    has_held: AtomicBool,
    gate: watch::Sender<bool>,
    held: Changes,
}

impl HeldStorage {
    pub fn holding_write_at(inner: Arc<MemoryStorage>, held_at: u64) -> Self {
        Self {
            inner,
            held_at,
            has_held: AtomicBool::new(false),
            gate: watch::Sender::new(false),
            held: Changes::default(),
        }
    }

    /// Whether the held write has arrived.
    pub fn has_held(&self) -> bool {
        self.has_held.load(Ordering::SeqCst)
    }

    /// Sees the held write arrive, when it arrives after this call.
    pub fn held(&self) -> watch::Receiver<u64> {
        self.held.subscribe()
    }

    pub fn release(&self) {
        self.gate.send_replace(true);
    }
}

#[async_trait]
impl StoragePort for HeldStorage {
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
        let is_first_here = offset == self.held_at && !self.has_held.swap(true, Ordering::SeqCst);
        if is_first_here {
            self.held.report();
            let mut gate = self.gate.subscribe();
            gate.wait_for(|is_open| *is_open)
                .await
                .expect("gate sender lives");
        }
        self.inner.write_at(part, offset, data).await
    }

    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError> {
        self.inner.read_at(part, range).await
    }

    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError> {
        self.inner.flush(part).await
    }

    async fn size(&self, part: &PartHandle) -> Result<u64, StorageError> {
        self.inner.size(part).await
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

/// Sleeps of more than half of [`TickClock::LONG`] wait for
/// [`TickClock::tick`], which moves monotonic time on by `LONG`; shorter
/// ones sleep on the [`PausedClock`].
pub struct TickClock {
    paused: PausedClock,
    ticks: watch::Sender<u32>,
}

impl TickClock {
    pub const LONG: Duration = Duration::from_secs(60);

    pub fn new() -> Self {
        Self {
            paused: PausedClock::default(),
            ticks: watch::Sender::new(0),
        }
    }

    /// Wakes the long sleepers.
    pub fn tick(&self) {
        self.ticks.send_modify(|ticks| *ticks += 1);
    }

    /// Sees every sleep that ends after this call.
    pub fn woke(&self) -> watch::Receiver<u64> {
        self.paused.woke()
    }

    fn offset(&self) -> Duration {
        Self::LONG * *self.ticks.borrow()
    }
}

#[async_trait]
impl ClockPort for TickClock {
    fn now(&self) -> Instant {
        self.paused.now() + self.offset()
    }

    fn wall(&self) -> Timestamp {
        self.paused.wall()
    }

    fn since_boot(&self) -> Duration {
        self.paused.since_boot() + self.offset()
    }

    async fn sleep(&self, duration: Duration) {
        if duration <= Self::LONG / 2 {
            self.paused.sleep(duration).await;
            return;
        }
        let mut ticks = self.ticks.subscribe();
        ticks.changed().await.expect("clock lives");
        self.paused.report_wake();
    }
}
