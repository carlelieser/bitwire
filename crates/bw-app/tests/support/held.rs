//! A storage that holds one write and a clock whose long sleeps wait for
//! the test, so a test can order what connections do.

use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, PartHandle, TargetPath};
use bw_core::ports::{ClockPort, FreeSpace, Preallocate, StorageError, StoragePort, Trashed};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryStorage;
use bytes::Bytes;
use tokio::sync::watch;

use super::RealClock;

/// [`MemoryStorage`] whose first write at `held_at` waits for the release.
pub struct HeldStorage {
    pub inner: Arc<MemoryStorage>,
    held_at: u64,
    has_held: AtomicBool,
    gate: watch::Sender<bool>,
}

impl HeldStorage {
    pub fn holding_write_at(inner: Arc<MemoryStorage>, held_at: u64) -> Self {
        Self {
            inner,
            held_at,
            has_held: AtomicBool::new(false),
            gate: watch::Sender::new(false),
        }
    }

    /// Whether the held write has arrived.
    pub fn has_held(&self) -> bool {
        self.has_held.load(Ordering::SeqCst)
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

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        let is_first_here = offset == self.held_at && !self.has_held.swap(true, Ordering::SeqCst);
        if is_first_here {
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

    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.inner.exists(file).await
    }

    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError> {
        self.inner.check_folder(folder).await
    }

    async fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError> {
        self.inner.free_space(folder).await
    }
}

/// Sleeps of more than half of [`TickClock::LONG`] wait for
/// [`TickClock::tick`], which moves monotonic time on by `LONG`; shorter
/// ones sleep for real.
pub struct TickClock {
    ticks: watch::Sender<u32>,
}

impl TickClock {
    pub const LONG: Duration = Duration::from_secs(60);

    pub fn new() -> Self {
        Self {
            ticks: watch::Sender::new(0),
        }
    }

    /// Wakes the long sleepers.
    pub fn tick(&self) {
        self.ticks.send_modify(|ticks| *ticks += 1);
    }

    fn offset(&self) -> Duration {
        Self::LONG * *self.ticks.borrow()
    }
}

#[async_trait]
impl ClockPort for TickClock {
    fn now(&self) -> Instant {
        Instant::now() + self.offset()
    }

    fn wall(&self) -> Timestamp {
        RealClock.wall()
    }

    async fn sleep(&self, duration: Duration) {
        if duration <= Self::LONG / 2 {
            tokio::time::sleep(duration).await;
            return;
        }
        let mut ticks = self.ticks.subscribe();
        ticks.changed().await.expect("clock lives");
    }
}
