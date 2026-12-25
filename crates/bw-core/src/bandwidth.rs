//! Buckets are byte positions, so a rate change keeps what was earned and
//! drops what was reserved beyond it.

use std::num::NonZeroU64;
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

pub const RATES: RangeInclusive<u64> = 1_000..=100_000_000_000;

/// Keeps bursts small; a sleep lasts whole milliseconds.
const MAX_PIECE: u64 = 64 * 1024;
const PIECES_AT_MOST_PER_SECOND: u64 = 1_000;
/// A sleep can wake this late without the bucket losing what it earned.
const IDLE_PER_SECOND: u64 = 50;
const PIECES_PER_SECOND: u64 = 4;
const NANOS_PER_SECOND: u128 = 1_000_000_000;
const LONGEST_WAIT: Duration = Duration::from_secs(86_400);

pub fn piece(rate: NonZeroU64) -> u64 {
    let most = MAX_PIECE.max(rate.get() / PIECES_AT_MOST_PER_SECOND);
    (rate.get() / PIECES_PER_SECOND).clamp(1, most)
}

pub fn idle_credit(rate: NonZeroU64) -> u64 {
    piece(rate).max(rate.get() / IDLE_PER_SECOND)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bucket {
    rate: Option<NonZeroU64>,
    since: Instant,
    earned: u64,
    granted: u64,
    /// Tells a holder its reservation was dropped by a rate change.
    version: u64,
}

impl Bucket {
    pub fn new(rate: Option<NonZeroU64>, now: Instant) -> Self {
        Self {
            rate,
            since: now,
            earned: 0,
            granted: 0,
            version: 0,
        }
    }

    pub fn rate(&self) -> Option<NonZeroU64> {
        self.rate
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// So no reservation made at the old rate is owed at the new one.
    pub fn set_rate(&mut self, rate: Option<NonZeroU64>, now: Instant) {
        self.earned = self.earned_at(now);
        self.granted = self.granted.min(self.earned);
        self.since = now;
        self.rate = rate;
        self.version += 1;
    }

    pub fn give_back(&mut self, bytes: u64) {
        self.granted = self.granted.saturating_sub(bytes);
    }

    pub fn reserve(&mut self, bytes: u64, now: Instant) -> Option<u64> {
        let rate = self.rate?;
        let floor = self.earned_at(now).saturating_sub(idle_credit(rate));
        self.granted = self.granted.max(floor).saturating_add(bytes);
        Some(self.granted)
    }

    pub fn ready_at(&self, position: u64) -> Option<Instant> {
        let rate = self.rate?;
        let owed = u128::from(position.saturating_sub(self.earned));
        let nanos = (owed * NANOS_PER_SECOND).div_ceil(u128::from(rate.get()));
        let wait = u64::try_from(nanos).map_or(LONGEST_WAIT, Duration::from_nanos);
        Some(self.since + wait.min(LONGEST_WAIT))
    }

    fn earned_at(&self, at: Instant) -> u64 {
        let Some(rate) = self.rate else {
            return self.granted;
        };
        let nanos = at.saturating_duration_since(self.since).as_nanos();
        let gained = nanos * u128::from(rate.get()) / NANOS_PER_SECOND;
        self.earned
            .saturating_add(u64::try_from(gained).unwrap_or(u64::MAX))
    }
}
