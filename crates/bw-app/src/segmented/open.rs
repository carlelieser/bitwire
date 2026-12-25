use std::sync::Arc;
use std::time::Instant;

use super::link::Link;
use super::segment::Segment;
use super::{Connections, Pending};
use crate::caps::Permit;

impl Connections {
    pub(super) fn fill(&mut self, now: Instant) {
        self.hand_over();
        while self.wants_connection(now) && !self.caps.is_held_back() {
            let Some(permit) = self.caps.try_acquire() else {
                self.acquiring = Some(self.caps.acquire());
                return;
            };
            if !self.open_next(permit, now) {
                return;
            }
        }
    }

    fn wants_connection(&self, now: Instant) -> bool {
        let has_work = !self.unassigned.is_empty() || self.running() > 0;
        let has_room = self.running() < self.allowed();
        let can_open = self.acquiring.is_none() && !self.is_quiet(now);
        has_work && has_room && can_open
    }

    pub(super) fn open_next(&mut self, permit: Permit, now: Instant) -> bool {
        let next = self.unassigned.pop();
        let Some(pending) = next.or_else(|| self.steal().map(Pending::fresh)) else {
            self.race(permit, now);
            return false;
        };
        let link = Link {
            retries: pending.retries,
            is_recheck: pending.is_recheck,
            ..Link::new(Arc::new(Segment::new(pending.range)), now, false)
        };
        self.open(link, permit);
        true
    }

    /// Counted past the bytes a response may hold under a content check, so a
    /// held range that cannot split leaves the next one to split.
    fn steal(&self) -> Option<std::ops::Range<u64>> {
        let (_, largest) = self.active().max_by_key(|(_, link)| link.segment.free())?;
        largest.segment.give_away(self.min_segment)
    }
}
