use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;

/// Virtual time. `sleep` advances the clock and returns at once, so tests
/// that wait minutes of backoff run instantly and in order.
#[derive(Debug)]
pub struct FakeClock {
    start: Instant,
    start_wall: Timestamp,
    elapsed: Mutex<Duration>,
}

impl FakeClock {
    pub fn new(start_wall: Timestamp) -> Self {
        Self {
            start: Instant::now(),
            start_wall,
            elapsed: Mutex::new(Duration::ZERO),
        }
    }

    pub fn advance(&self, duration: Duration) {
        *self.elapsed.lock().expect("clock lock") += duration;
    }

    pub fn elapsed(&self) -> Duration {
        *self.elapsed.lock().expect("clock lock")
    }
}

#[async_trait]
impl ClockPort for FakeClock {
    fn now(&self) -> Instant {
        self.start + self.elapsed()
    }

    fn wall(&self) -> Timestamp {
        let seconds = i64::try_from(self.elapsed().as_secs()).unwrap_or(i64::MAX);
        Timestamp(self.start_wall.0.saturating_add(seconds))
    }

    fn since_boot(&self) -> Duration {
        self.elapsed()
    }

    async fn sleep(&self, duration: Duration) {
        self.advance(duration);
    }
}
