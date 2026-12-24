use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;

/// The system clock, with Tokio timers. Monotonic time is Tokio's, the
/// clock its timers wait on, so the two agree when a test pauses it.
#[derive(Clone, Copy, Debug, Default)]
pub struct TokioClock;

#[async_trait]
impl ClockPort for TokioClock {
    fn now(&self) -> Instant {
        tokio::time::Instant::now().into_std()
    }

    /// Before 1970 reads as the epoch: a clock that far off cannot date records anyway.
    fn wall(&self) -> Timestamp {
        let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Timestamp(i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX))
    }

    fn since_boot(&self) -> Duration {
        crate::boot::since_boot()
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}
