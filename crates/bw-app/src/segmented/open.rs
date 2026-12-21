//! Opening connections up to the job's count while the caps have room.

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use super::Connections;
use super::link::Link;
use super::segment::Segment;
use crate::caps::Permit;

impl Connections {
    /// Opens connections up to the count while the caps have room, and
    /// otherwise waits in line for the next permit.
    pub(super) fn fill(&mut self, now: Instant) {
        while self.wants_connection() {
            let Some(permit) = self.caps.try_acquire() else {
                self.acquiring = Some(self.caps.acquire());
                return;
            };
            if !self.open_next(permit, now) {
                return;
            }
        }
    }

    fn wants_connection(&self) -> bool {
        let has_work = !self.unassigned.is_empty() || self.running() > 0;
        let has_room = self.running() < self.adapt.target;
        has_work && has_room && self.acquiring.is_none()
    }

    /// Opens an unassigned range, else half of the largest; false once
    /// neither is left, after trying a race with the permit.
    pub(super) fn open_next(&mut self, permit: Permit, now: Instant) -> bool {
        let Some(range) = self.unassigned.pop().or_else(|| self.steal()) else {
            self.race(permit, now);
            return false;
        };
        let link = Link::new(Arc::new(Segment::new(range)), now, false);
        self.open(link, permit);
        true
    }

    fn steal(&self) -> Option<Range<u64>> {
        let (_, largest) = self.active().max_by_key(|(_, link)| {
            let rest = link.segment.remaining();
            rest.end - rest.start
        })?;
        largest.segment.give_away(self.min_segment)
    }
}
