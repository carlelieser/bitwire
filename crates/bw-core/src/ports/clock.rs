use std::time::{Duration, Instant};

use async_trait::async_trait;

use crate::time::Timestamp;

/// Monotonic and wall time, and timers. The core never reads the system
/// clock directly, so tests can drive time with a fake clock.
#[async_trait]
pub trait ClockPort: Send + Sync {
    /// Monotonic time, for timeouts, rates, and backoff.
    fn now(&self) -> Instant;

    /// Wall time, for records shown to users and for `expires_at`.
    fn wall(&self) -> Timestamp;

    /// Completes once `duration` has passed on this clock.
    async fn sleep(&self, duration: Duration);
}
