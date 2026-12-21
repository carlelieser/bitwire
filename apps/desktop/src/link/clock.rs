//! The system clock, with Tokio timers. The engine has the same clock in a
//! runtime crate, which the shell is not allowed to depend on.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;

#[derive(Clone, Copy, Debug, Default)]
pub struct TokioClock;

#[async_trait]
impl ClockPort for TokioClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    /// Before 1970 reads as the epoch.
    fn wall(&self) -> Timestamp {
        let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Timestamp(i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX))
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}
