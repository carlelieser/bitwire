//! One range being fetched. Connections claim its bytes in order; a split
//! or a replacement takes from its end.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bw_core::segment::split;

#[derive(Debug)]
pub(super) struct Segment {
    claims: Mutex<Claims>,
    is_raced: AtomicBool,
}

#[derive(Debug)]
struct Claims {
    /// What no connection has claimed yet.
    rest: Range<u64>,
    /// Starts of claims whose write has not finished.
    writing: BTreeSet<u64>,
    /// Where each connection's hold ends: a split leaves the bytes before
    /// it to that connection, asked for in a response that may be under a
    /// content check.
    holds: BTreeMap<u64, u64>,
    next_holder: u64,
}

/// The bytes one connection keeps from a split; given up when dropped.
#[derive(Debug)]
pub(super) struct Hold {
    segment: Arc<Segment>,
    holder: u64,
}

impl Hold {
    /// Keeps the bytes before `end` from a split.
    pub fn keep(&self, end: u64) {
        self.segment.lock().holds.insert(self.holder, end);
    }

    pub fn release(&self) {
        self.segment.lock().holds.remove(&self.holder);
    }

    /// Where the bytes it keeps from a split end, if it keeps any.
    pub fn kept(&self) -> Option<u64> {
        self.segment.lock().holds.get(&self.holder).copied()
    }

    /// The segment whose bytes it keeps.
    pub fn segment(&self) -> &Arc<Segment> {
        &self.segment
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        // A poisoned lock already ends the transfer.
        if let Ok(mut claims) = self.segment.claims.lock() {
            claims.holds.remove(&self.holder);
        }
    }
}

impl Segment {
    pub fn new(range: Range<u64>) -> Self {
        let claims = Claims {
            rest: range,
            writing: BTreeSet::new(),
            holds: BTreeMap::new(),
            next_holder: 0,
        };
        Self {
            claims: Mutex::new(claims),
            is_raced: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Claims> {
        self.claims.lock().expect("segment lock")
    }

    pub fn remaining(&self) -> Range<u64> {
        self.lock().rest.clone()
    }

    pub fn is_done(&self) -> bool {
        self.lock().rest.is_empty()
    }

    /// Claims the unclaimed part of the `length` bytes a stream holds at
    /// `position`. A stream behind another on this segment claims nothing.
    pub fn claim(&self, position: u64, length: u64) -> Range<u64> {
        let mut claims = self.lock();
        let start = position.max(claims.rest.start);
        let end = position.saturating_add(length).min(claims.rest.end);
        if start >= end {
            return start..start;
        }
        claims.rest.start = end;
        claims.writing.insert(start);
        start..end
    }

    /// Whether a claimed range is still being written.
    pub fn is_writing(&self) -> bool {
        !self.lock().writing.is_empty()
    }

    /// Records a claim's write as over, whether or not it landed.
    pub fn finished(&self, claimed: &Range<u64>) {
        self.lock().writing.remove(&claimed.start);
    }

    /// How much is left past every connection's hold, for a split.
    pub fn free(&self) -> u64 {
        let free = self.lock().free();
        free.end - free.start
    }

    /// A hold for one more connection on the segment, keeping nothing yet.
    pub fn hold(self: &Arc<Self>) -> Hold {
        let mut claims = self.lock();
        let holder = claims.next_holder;
        claims.next_holder += 1;
        Hold {
            segment: Arc::clone(self),
            holder,
        }
    }

    /// Gives away the second half of what is left past every connection's
    /// hold, if both halves are big enough.
    pub fn give_away(&self, min_segment: u64) -> Option<Range<u64>> {
        let mut claims = self.lock();
        let (_, give) = split(&claims.free(), min_segment)?;
        claims.rest.end = give.start;
        Some(give)
    }

    /// Takes everything left, so the connections on it stop.
    pub fn take_rest(&self) -> Range<u64> {
        let mut claims = self.lock();
        let rest = claims.rest.clone();
        claims.rest.end = rest.start;
        rest
    }

    /// Marks the segment raced; false if it already was.
    pub fn start_race(&self) -> bool {
        !self.is_raced.swap(true, Ordering::Relaxed)
    }
}

impl Claims {
    /// What is left past every hold.
    fn free(&self) -> Range<u64> {
        let held = self.holds.values().max().copied().unwrap_or(self.rest.start);
        held.clamp(self.rest.start, self.rest.end)..self.rest.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_racer_behind_claims_nothing_and_ahead_claims_the_rest() {
        let segment = Segment::new(0..100);
        assert_eq!(segment.claim(0, 40), 0..40, "the original claims first");

        assert!(segment.claim(0, 30).is_empty(), "the racer is behind");
        assert_eq!(segment.claim(30, 30), 40..60, "the racer passes the original");
        assert!(segment.claim(40, 20).is_empty(), "now the original is behind");
        assert_eq!(
            segment.claim(60, 10),
            60..70,
            "and claims again once it passes the racer"
        );
    }

    #[test]
    fn a_segment_is_writing_until_every_claim_finished() {
        let segment = Segment::new(0..100);
        let first = segment.claim(0, 40);
        let second = segment.claim(40, 40);

        segment.finished(&second);
        assert!(segment.is_writing(), "the first claim is still being written");
        segment.finished(&first);
        assert!(!segment.is_writing());
    }

    const BLOCK: u64 = 64 * 1024;

    #[test]
    fn a_split_leaves_the_held_bytes() {
        let segment = Arc::new(Segment::new(0..8 * BLOCK));
        let hold = segment.hold();
        hold.keep(6 * BLOCK);

        assert_eq!(segment.give_away(BLOCK), Some(7 * BLOCK..8 * BLOCK));
        assert_eq!(segment.remaining(), 0..7 * BLOCK);
    }

    #[test]
    fn a_connection_giving_up_its_hold_leaves_the_others() {
        let segment = Arc::new(Segment::new(0..8 * BLOCK));
        let checked = segment.hold();
        checked.keep(6 * BLOCK);
        let racer = segment.hold();
        racer.keep(2 * BLOCK);

        racer.release();
        assert_eq!(segment.give_away(BLOCK), Some(7 * BLOCK..8 * BLOCK));
        drop(checked);
        assert_eq!(segment.give_away(BLOCK), Some(3 * BLOCK..7 * BLOCK));
    }

    #[test]
    fn taking_the_rest_ends_further_claims() {
        let segment = Segment::new(0..100);
        segment.claim(0, 10);

        assert_eq!(segment.take_rest(), 10..100);
        assert!(segment.claim(10, 10).is_empty());
        assert!(segment.is_done());
    }
}
