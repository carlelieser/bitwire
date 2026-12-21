//! One range being fetched. Connections claim its bytes in order; a split
//! or a replacement takes from its end.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::segment::split;

#[derive(Debug)]
pub(super) struct Segment {
    /// Where the segment began; bytes from here on are written in order.
    pub first: u64,
    claims: Mutex<Claims>,
    is_raced: AtomicBool,
}

#[derive(Debug)]
struct Claims {
    /// What no connection has claimed yet.
    rest: Range<u64>,
    /// Starts of claims whose write has not finished.
    writing: BTreeSet<u64>,
}

impl Segment {
    pub fn new(range: Range<u64>) -> Self {
        let claims = Claims {
            rest: range.clone(),
            writing: BTreeSet::new(),
        };
        Self {
            first: range.start,
            claims: Mutex::new(claims),
            is_raced: AtomicBool::new(false),
        }
    }

    /// The rest of a segment whose bytes from `first` up to `range` are
    /// written, so progress spans the whole segment.
    pub fn resumed(first: u64, range: Range<u64>) -> Self {
        Self {
            first,
            ..Self::new(range)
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

    /// Records a claim as written; returns how far from `first` every byte
    /// is written.
    pub fn written(&self, claimed: &Range<u64>) -> u64 {
        let mut claims = self.lock();
        claims.writing.remove(&claimed.start);
        claims.writing.first().copied().unwrap_or(claims.rest.start)
    }

    /// Gives away the second half of what is left, if both halves are big enough.
    pub fn give_away(&self, min_segment: u64) -> Option<Range<u64>> {
        let mut claims = self.lock();
        let (keep, give) = split(&claims.rest, min_segment)?;
        claims.rest = keep;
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
    fn written_reaches_only_as_far_as_the_first_unfinished_write() {
        let segment = Segment::new(0..100);
        let first = segment.claim(0, 40);
        let second = segment.claim(40, 40);

        assert_eq!(
            segment.written(&second),
            0,
            "the first claim is still being written"
        );
        assert_eq!(segment.written(&first), 80);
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
