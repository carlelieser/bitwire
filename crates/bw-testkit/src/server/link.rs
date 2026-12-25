//! A shaped link: one token bucket that every response of a server shares,
//! so a loopback server sends no faster than the link it stands in for.

use std::time::{Duration, Instant};

const NANOS: i128 = 1_000_000_000;

/// A token bucket of `burst` bytes that fills at a rate in bytes a second.
/// Its level is kept in billionths of a byte, so its arithmetic is exact;
/// a sender that takes more than the level holds waits off the debt.
#[derive(Clone, Debug)]
pub struct Link {
    rate: i128,
    burst: i128,
    level: i128,
    at: Option<Instant>,
}

impl Link {
    /// A full bucket; a rate of 0 is taken as 1 byte a second.
    pub fn new(bytes_per_second: u64, burst: u64) -> Self {
        let burst = i128::from(burst) * NANOS;
        Self {
            rate: i128::from(bytes_per_second.max(1)),
            burst,
            level: burst,
            at: None,
        }
    }

    /// Takes `bytes` at `now`: how long their sender waits before sending them.
    pub fn take(&mut self, now: Instant, bytes: u64) -> Duration {
        let elapsed = self
            .at
            .map_or(0, |at| now.saturating_duration_since(at).as_nanos());
        self.at = Some(self.at.map_or(now, |at| at.max(now)));
        let filled = i128::try_from(elapsed)
            .unwrap_or(i128::MAX)
            .saturating_mul(self.rate);
        self.level = self.level.saturating_add(filled).min(self.burst) - i128::from(bytes) * NANOS;
        if self.level >= 0 {
            return Duration::ZERO;
        }
        let nanos = (-self.level + self.rate - 1) / self.rate;
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }
}
