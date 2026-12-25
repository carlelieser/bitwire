//! The engine reads the time since boot only with the wall clock, so
//! counting those reads shows each reading it takes.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;

pub struct ReadingClock {
    inner: Arc<ManualClock>,
    readings: AtomicU64,
}

impl ReadingClock {
    pub fn new(inner: Arc<ManualClock>) -> Self {
        Self {
            inner,
            readings: AtomicU64::new(0),
        }
    }

    pub fn readings(&self) -> u64 {
        self.readings.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ClockPort for ReadingClock {
    fn now(&self) -> Instant {
        self.inner.now()
    }

    fn wall(&self) -> Timestamp {
        self.inner.wall()
    }

    fn since_boot(&self) -> Duration {
        self.readings.fetch_add(1, Ordering::SeqCst);
        self.inner.since_boot()
    }

    async fn sleep(&self, duration: Duration) {
        self.inner.sleep(duration).await;
    }
}
