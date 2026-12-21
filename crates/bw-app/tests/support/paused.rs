//! Tokio's clock as the engine's, for tests that run with time paused: it
//! moves only when every task waits, straight to the next timer.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;

pub struct PausedClock {
    origin: Instant,
    tokio_origin: tokio::time::Instant,
}

impl Default for PausedClock {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
            tokio_origin: tokio::time::Instant::now(),
        }
    }
}

impl PausedClock {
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
        let seconds = i64::try_from(self.elapsed().as_secs()).expect("fits");
        Timestamp(1_700_000_000 + seconds)
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}
