//! Tokio's clock as the engine's, for tests that run with time paused: it
//! moves only when every task waits, straight to the next timer.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use bw_testkit::fakes::Changes;
use tokio::sync::watch;

const START_WALL: i64 = 1_700_000_000;

/// Reports each of the engine's sleeps that ends, so a test waiting on the
/// engine looks again whenever a timer of the engine fires.
pub struct PausedClock {
    origin: Instant,
    tokio_origin: tokio::time::Instant,
    /// A wall time that moves only when set, when there is one.
    set_wall: Option<AtomicI64>,
    woke: Changes,
}

impl Default for PausedClock {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
            tokio_origin: tokio::time::Instant::now(),
            set_wall: None,
            woke: Changes::default(),
        }
    }
}

impl PausedClock {
    /// A clock whose wall time stays at `seconds` until set, so a test can
    /// say how many seconds pass between two steps.
    pub fn with_wall_at(seconds: i64) -> Self {
        Self {
            set_wall: Some(AtomicI64::new(seconds)),
            ..Self::default()
        }
    }

    pub fn set_wall(&self, seconds: i64) {
        let wall = self.set_wall.as_ref().expect("a clock made with_wall_at");
        wall.store(seconds, Ordering::SeqCst);
    }

    /// Sees every sleep that ends after this call.
    pub fn woke(&self) -> watch::Receiver<u64> {
        self.woke.subscribe()
    }

    /// Reports a sleep that a clock wrapping this one ended.
    pub(super) fn report_wake(&self) {
        self.woke.report();
    }

    fn elapsed(&self) -> Duration {
        self.tokio_origin.elapsed()
    }
}

#[async_trait]
impl ClockPort for PausedClock {
    fn now(&self) -> Instant {
        self.origin + self.elapsed()
    }

    fn wall(&self) -> Timestamp {
        if let Some(wall) = &self.set_wall {
            return Timestamp(wall.load(Ordering::SeqCst));
        }
        let seconds = i64::try_from(self.elapsed().as_secs()).expect("fits");
        Timestamp(START_WALL + seconds)
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
        self.report_wake();
    }
}
