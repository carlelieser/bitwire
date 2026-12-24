//! A torrent's trackers in their BEP 12 tiers, with each tracker's own
//! backoff: a round tries the first tier's trackers in order, the next
//! tier only once each of those failed, and a tracker that answers moves
//! to the front of its tier.

use std::time::{Duration, Instant};

use url::Url;

/// The wait after a tracker's first failure; each further one doubles
/// it, up to [`MAX_BACKOFF`].
pub(super) const FIRST_BACKOFF: Duration = Duration::from_secs(30);
pub(super) const MAX_BACKOFF: Duration = Duration::from_secs(60 * 60);

#[derive(Debug)]
pub(super) struct Tracker {
    pub url: Url,
    failures: u32,
    retry_at: Option<Instant>,
}

impl Tracker {
    fn new(url: Url) -> Self {
        Self {
            url,
            failures: 0,
            retry_at: None,
        }
    }

    fn is_ready(&self, now: Instant) -> bool {
        self.retry_at.is_none_or(|at| at <= now)
    }
}

/// Where a tracker sits: its tier, and its place in the tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Seat {
    pub tier: usize,
    pub index: usize,
}

#[derive(Debug, Default)]
pub(super) struct Tiers(Vec<Vec<Tracker>>);

impl Tiers {
    pub fn new(tiers: Vec<Vec<Url>>) -> Self {
        let tiers = tiers.into_iter().filter(|tier| !tier.is_empty());
        Self(
            tiers
                .map(|tier| tier.into_iter().map(Tracker::new).collect())
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, seat: Seat) -> Option<&Tracker> {
        self.0.get(seat.tier)?.get(seat.index)
    }

    /// Each tracker with its tier, in the order a round tries them.
    pub fn listed(&self) -> impl Iterator<Item = (usize, &Tracker)> {
        let tiers = self.0.iter().enumerate();
        tiers.flat_map(|(tier, trackers)| trackers.iter().map(move |tracker| (tier, tracker)))
    }

    /// The first tracker from `from` on that may be asked at `now`.
    pub fn next_ready(&self, from: Seat, now: Instant) -> Option<Seat> {
        let seats = self
            .0
            .iter()
            .enumerate()
            .flat_map(|(tier, trackers)| (0..trackers.len()).map(move |index| Seat { tier, index }));
        let mut later = seats.skip_while(|seat| (seat.tier, seat.index) < (from.tier, from.index));
        later.find(|seat| self.get(*seat).is_some_and(|tracker| tracker.is_ready(now)))
    }

    /// When the first tracker in backoff may be asked again.
    pub fn earliest_retry(&self) -> Option<Instant> {
        self.0
            .iter()
            .flatten()
            .filter_map(|tracker| tracker.retry_at)
            .min()
    }

    /// The tracker at `seat` answered: its backoff ends and it moves to
    /// the front of its tier, where it is now.
    pub fn answered(&mut self, seat: Seat) -> Seat {
        let Some(tier) = self.0.get_mut(seat.tier) else {
            return seat;
        };
        let mut tracker = tier.remove(seat.index);
        tracker.failures = 0;
        tracker.retry_at = None;
        tier.insert(0, tracker);
        Seat { index: 0, ..seat }
    }

    /// The tracker at `seat` failed at `now`: it waits before it is asked
    /// again, longer after each failure in a row.
    pub fn failed(&mut self, seat: Seat, now: Instant) {
        let Some(tracker) = self
            .0
            .get_mut(seat.tier)
            .and_then(|tier| tier.get_mut(seat.index))
        else {
            return;
        };
        tracker.failures = tracker.failures.saturating_add(1);
        tracker.retry_at = Some(now + backoff(tracker.failures));
    }
}

/// The wait after `failures` failures in a row.
fn backoff(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    FIRST_BACKOFF.saturating_mul(1 << doublings).min(MAX_BACKOFF)
}
