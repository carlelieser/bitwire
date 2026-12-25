use std::time::{Duration, Instant};

use async_trait::async_trait;

use crate::time::Timestamp;

/// The core never reads the system clock directly, so tests can fake time.
#[async_trait]
pub trait ClockPort: Send + Sync {
    /// Monotonic, for timeouts, rates, and backoff.
    fn now(&self) -> Instant;

    /// Wall time, for records shown to users and for `expires_at`.
    fn wall(&self) -> Timestamp;

    /// Keeps counting while the machine sleeps, unlike `now`, to tell how far
    /// the wall clock should have moved.
    fn since_boot(&self) -> Duration;

    async fn sleep(&self, duration: Duration);
}
