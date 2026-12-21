//! What one job has paid for in each bucket above it. A bucket is paid in
//! blocks of its own piece size, the same for every job under it, so jobs
//! share it by bytes, not by turns. One block is reserved ahead, so a wait
//! for one bucket overlaps the pace of another. A rate change forfeits
//! what was paid at the old rate, so it applies from the next piece.

use std::time::Instant;

use bw_core::bandwidth::{Bucket, piece};

use super::Level;

#[derive(Default)]
pub(super) struct Credit {
    held: Vec<Held>,
    /// The limiter's rates version the paid bytes were earned under.
    version: u64,
}

struct Held {
    level: Level,
    /// Bytes of earned blocks not passed yet.
    paid: u64,
    /// A block reserved and maybe not earned yet: its position and size.
    next: Option<(u64, u64)>,
}

impl Credit {
    /// Lets `bytes` pass now and reserves ahead, or returns when the
    /// first bucket still short of them will have earned enough.
    /// `buckets` are the limited ones above the job.
    pub fn settle(
        &mut self,
        buckets: &mut [(Level, &mut Bucket)],
        bytes: u64,
        now: Instant,
    ) -> Option<Instant> {
        let mut due: Option<Instant> = None;
        for (level, bucket) in buckets.iter_mut() {
            let held = self.held(*level);
            if let Some(ready) = held.cover(bucket, bytes, now) {
                due = Some(due.map_or(ready, |due| due.max(ready)));
            }
        }
        if due.is_some() {
            return due;
        }
        for (level, bucket) in buckets.iter_mut() {
            let held = self.held(*level);
            held.paid = held.paid.saturating_sub(bytes);
            held.reserve_ahead(bucket, now);
        }
        None
    }

    /// Forfeits what was paid before the rates last changed.
    pub fn renew(&mut self, version: u64) {
        if self.version == version {
            return;
        }
        self.version = version;
        for held in &mut self.held {
            held.paid = 0;
        }
    }

    fn held(&mut self, level: Level) -> &mut Held {
        let index = match self.held.iter().position(|held| held.level == level) {
            Some(index) => index,
            None => {
                self.held.push(Held {
                    level,
                    paid: 0,
                    next: None,
                });
                self.held.len() - 1
            }
        };
        &mut self.held[index]
    }
}

impl Held {
    /// Adds earned blocks until `bytes` are paid; returns when the block
    /// still needed is earned, if it is not yet.
    fn cover(&mut self, bucket: &mut Bucket, bytes: u64, now: Instant) -> Option<Instant> {
        while self.paid < bytes {
            self.reserve_ahead(bucket, now);
            let (position, size) = self.next?;
            let ready = bucket.ready_at(position)?;
            if ready > now {
                return Some(ready);
            }
            self.paid += size;
            self.next = None;
        }
        None
    }

    fn reserve_ahead(&mut self, bucket: &mut Bucket, now: Instant) {
        if self.next.is_some() {
            return;
        }
        let Some(rate) = bucket.rate() else {
            return;
        };
        let size = piece(rate);
        self.next = bucket.reserve(size, now).map(|position| (position, size));
    }
}
