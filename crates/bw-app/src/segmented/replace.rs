//! Replacing what holds a job up: connections far slower than the rest,
//! and in the endgame the slowest range, which a second connection races.

use std::sync::Arc;
use std::time::Instant;

use tokio::task::Id;

use super::adapt::{is_slow, median};
use super::link::Link;
use super::segment::Segment;
use super::{Connections, Pending};
use crate::caps::Permit;

/// A retired connection's range, held back while that connection still
/// writes to the segment.
#[derive(Debug)]
pub(super) struct Handover {
    pub segment: Arc<Segment>,
    pub pending: Pending,
}

impl Connections {
    /// Races the slowest range when little is left, so one stalled
    /// connection cannot hold up the whole job. A connection is raced only
    /// once it has run for a sample, and not while the limiter holds the
    /// job back: its speed is the limit's then, and a racer's bytes would
    /// spend the limit twice.
    pub(super) fn race(&mut self, permit: Permit, now: Instant) {
        if self.is_paced || !self.is_endgame() {
            return;
        }
        let Some(id) = self.slowest() else {
            return;
        };
        let link = &self.links[&id];
        if now.saturating_duration_since(link.opened_at) < self.tuning.sample_every {
            return;
        }
        let segment = Arc::clone(&link.segment);
        if !segment.is_done() && segment.start_race() {
            self.open(Link::new(segment, now, true), permit);
        }
    }

    pub(super) fn is_endgame(&self) -> bool {
        let Some(size) = self.fetch.size else {
            return false;
        };
        let held = self.active().filter(|(_, link)| !link.is_racer);
        let left: u64 = held
            .map(|(_, link)| link.segment.remaining())
            .chain(self.unassigned.iter().map(|pending| pending.range.clone()))
            .chain(
                self.retrying
                    .iter()
                    .map(|retrying| retrying.pending.range.clone()),
            )
            .chain(
                self.handovers
                    .iter()
                    .map(|handover| handover.pending.range.clone()),
            )
            .map(|range| range.end - range.start)
            .sum();
        u128::from(left) * 1_000 <= u128::from(size) * u128::from(self.tuning.endgame_permille)
    }

    pub(super) fn slowest(&self) -> Option<Id> {
        let held = self.active().filter(|(_, link)| !link.is_racer);
        held.min_by_key(|(_, link)| link.bytes_per_second)
            .map(|(id, _)| *id)
    }

    /// Retires the slowest connections beyond what the limit leaves room
    /// for; their ranges go to the others.
    pub(super) fn trim(&mut self) {
        while self.running() > self.allowed() {
            let Some(id) = self.slowest() else {
                return;
            };
            self.retire(id);
        }
    }

    /// Retires connections under `slow_percent` of the median speed for
    /// `slow_for`; their ranges go to new connections.
    pub(super) fn replace_slow(&mut self, now: Instant) {
        let tuning = self.tuning;
        let is_measured = |link: &Link| {
            !link.is_retired
                && !link.is_racer
                && now.saturating_duration_since(link.opened_at) >= tuning.sample_every
        };
        let mut speeds: Vec<u64> = self
            .links
            .values()
            .filter(|link| is_measured(link))
            .map(|link| link.bytes_per_second)
            .collect();
        let Some(median) = median(&mut speeds).filter(|_| speeds.len() >= 2) else {
            return;
        };
        let mut slow = Vec::new();
        for (id, link) in self.links.iter_mut().filter(|(_, link)| is_measured(link)) {
            if !is_slow(link.bytes_per_second, median, &tuning) {
                link.slow_since = None;
                continue;
            }
            let since = *link.slow_since.get_or_insert(now);
            if now.saturating_duration_since(since) >= tuning.slow_for {
                slow.push(*id);
            }
        }
        for id in slow {
            self.retire(id);
        }
    }

    /// Takes the connection's range away; it goes to the next one to open
    /// once the connection's last write has landed.
    pub(super) fn retire(&mut self, id: Id) {
        let link = &self.links[&id];
        let segment = Arc::clone(&link.segment);
        let range = segment.take_rest();
        if !range.is_empty() {
            let pending = Pending::of(link, range);
            let segment = Arc::clone(&segment);
            self.handovers.push(Handover { segment, pending });
        }
        self.retire_segment(&segment);
    }

    /// Queues each retired range whose segment has no write in flight, so
    /// no two connections write the same bytes.
    pub(super) fn hand_over(&mut self) {
        let (ready, waiting) = std::mem::take(&mut self.handovers)
            .into_iter()
            .partition::<Vec<_>, _>(|handover| !handover.segment.is_writing());
        self.handovers = waiting;
        self.unassigned
            .extend(ready.into_iter().map(|handover| handover.pending));
    }

    /// Every other connection on a finished or retired segment ends soon.
    /// The claims of responses they will not finish checking are fetched
    /// again, once their writes have landed.
    pub(super) fn retire_segment(&mut self, segment: &Arc<Segment>) {
        let sharing = self
            .links
            .values_mut()
            .filter(|link| Arc::ptr_eq(&link.segment, segment));
        for link in sharing {
            link.is_retired = true;
            let unchecked = link.read.take_unchecked().into_iter();
            self.handovers.extend(unchecked.map(|range| Handover {
                segment: Arc::clone(segment),
                pending: Pending::of(link, range),
            }));
        }
    }
}
