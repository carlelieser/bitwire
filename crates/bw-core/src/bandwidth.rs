//! Token buckets for the download limiter (ARCHITECTURE §7.4), kept as byte
//! positions: a reservation is the position its last byte reaches, and it
//! passes once the bucket has earned that far. A rate change keeps what
//! was earned and drops what was reserved beyond it, so the new rate
//! applies to every byte from the change on.

use std::num::NonZeroU64;
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

/// The rates a limit may take, in bytes per second: 1 KB/s to 100 GB/s.
pub const RATES: RangeInclusive<u64> = 1_000..=100_000_000_000;

/// The most one reservation takes, so bursts stay small, unless a
/// millisecond of the rate is more: a sleep lasts whole milliseconds.
const MAX_PIECE: u64 = 64 * 1024;
const PIECES_AT_MOST_PER_SECOND: u64 = 1_000;
/// The share of a second an idle bucket keeps, when that is more than a
/// piece: a sleep can wake this late without the bucket losing what it
/// earned meanwhile.
const IDLE_PER_SECOND: u64 = 50;
/// At low rates a piece is this share of a second, so a connection still
/// delivers several times a second.
const PIECES_PER_SECOND: u64 = 4;
const NANOS_PER_SECOND: u128 = 1_000_000_000;
/// The furthest ahead [`Bucket::ready_at`] looks; a caller looks again then.
const LONGEST_WAIT: Duration = Duration::from_secs(86_400);

/// The most bytes one reservation takes at `rate`.
pub fn piece(rate: NonZeroU64) -> u64 {
    let most = MAX_PIECE.max(rate.get() / PIECES_AT_MOST_PER_SECOND);
    (rate.get() / PIECES_PER_SECOND).clamp(1, most)
}

/// The credit an idle bucket keeps at `rate`: a piece, or 20 ms of the
/// rate when that is more.
pub fn idle_credit(rate: NonZeroU64) -> u64 {
    piece(rate).max(rate.get() / IDLE_PER_SECOND)
}

/// One level of the limiter: the engine, a queue, or a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bucket {
    /// Bytes per second; `None` is unlimited.
    rate: Option<NonZeroU64>,
    /// When `earned` was last set.
    since: Instant,
    /// The position earned by `since`.
    earned: u64,
    /// The position the last reservation reaches.
    granted: u64,
    /// Counts the rate changes, so a holder of a reservation made before
    /// one knows it was dropped.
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

    /// Counts the rate changes: a reservation made under another version
    /// was dropped.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Changes the rate from `now` on and drops every reservation not
    /// earned yet, so none made at the old rate is owed at the new one.
    /// A bucket that was unlimited starts from what it granted.
    pub fn set_rate(&mut self, rate: Option<NonZeroU64>, now: Instant) {
        self.earned = self.earned_at(now);
        self.granted = self.granted.min(self.earned);
        self.since = now;
        self.rate = rate;
        self.version += 1;
    }

    /// Takes back `bytes` reserved under the current version and never
    /// passed, so they go to the next reservation.
    pub fn give_back(&mut self, bytes: u64) {
        self.granted = self.granted.saturating_sub(bytes);
    }

    /// Reserves `bytes` and returns the position they reach; `None` when
    /// unlimited, so nothing waits. Credit left unused keeps
    /// [`idle_credit`] at most.
    pub fn reserve(&mut self, bytes: u64, now: Instant) -> Option<u64> {
        let rate = self.rate?;
        let floor = self.earned_at(now).saturating_sub(idle_credit(rate));
        self.granted = self.granted.max(floor).saturating_add(bytes);
        Some(self.granted)
    }

    /// When the bucket has earned `position`, but at most a day after the
    /// last rate change; `None` when unlimited.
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
