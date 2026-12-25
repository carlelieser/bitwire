use std::time::{Duration, Instant};

use url::Url;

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

    pub fn listed(&self) -> impl Iterator<Item = (usize, &Tracker)> {
        let tiers = self.0.iter().enumerate();
        tiers.flat_map(|(tier, trackers)| trackers.iter().map(move |tracker| (tier, tracker)))
    }

    pub fn next_ready(&self, from: Seat, now: Instant) -> Option<Seat> {
        let seats = self
            .0
            .iter()
            .enumerate()
            .flat_map(|(tier, trackers)| (0..trackers.len()).map(move |index| Seat { tier, index }));
        let mut later = seats.skip_while(|seat| (seat.tier, seat.index) < (from.tier, from.index));
        later.find(|seat| self.get(*seat).is_some_and(|tracker| tracker.is_ready(now)))
    }

    pub fn earliest_retry(&self) -> Option<Instant> {
        self.0
            .iter()
            .flatten()
            .filter_map(|tracker| tracker.retry_at)
            .min()
    }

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

fn backoff(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    FIRST_BACKOFF.saturating_mul(1 << doublings).min(MAX_BACKOFF)
}
