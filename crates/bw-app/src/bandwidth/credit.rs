//! What one job has paid for in each bucket above it. A bucket is paid in
//! blocks of its own piece size, the same for every job under it, so jobs
//! share it by bytes, not by turns. One block is reserved ahead, so a wait
//! for one bucket overlaps the pace of another. A bucket's rate change
//! forfeits what was paid and reserved in it at the old rate, so the new
//! one applies from the next piece; other buckets keep theirs.

use std::time::Instant;

use bw_core::bandwidth::{Bucket, piece};

use super::tree::Level;

#[derive(Default)]
pub(super) struct Credit {
    held: Vec<Held>,
}

/// Bytes a job paid or reserved in a bucket and will not pass.
pub(super) struct Unused {
    pub level: Level,
    pub version: u64,
    pub bytes: u64,
}

struct Held {
    level: Level,
    /// The bucket's version `paid` and `next` were reserved under.
    version: u64,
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
            let held = self.held(*level, bucket.version());
            if let Some(ready) = held.cover(bucket, bytes, now) {
                due = Some(due.map_or(ready, |due| due.max(ready)));
            }
        }
        if due.is_some() {
            return due;
        }
        for (level, bucket) in buckets.iter_mut() {
            let held = self.held(*level, bucket.version());
            held.paid = held.paid.saturating_sub(bytes);
            held.reserve_ahead(bucket, now);
        }
        None
    }

    /// Counts `bytes` already taken from every bucket as paid again.
    pub fn refund(&mut self, bytes: u64) {
        for held in &mut self.held {
            held.paid += bytes;
        }
    }

    /// Takes out what is held in the buckets `is_kept` refuses, to give
    /// back: their level, version, and the bytes paid or reserved.
    pub fn take_out(&mut self, is_kept: impl Fn(Level) -> bool) -> Vec<Unused> {
        if self.held.iter().all(|held| is_kept(held.level)) {
            return Vec::new();
        }
        let (kept, out) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|held| is_kept(held.level));
        self.held = kept;
        out.into_iter().map(Held::unused).collect()
    }

    /// What is held in `level`'s bucket, nothing once its rate changed
    /// since `version`.
    fn held(&mut self, level: Level, version: u64) -> &mut Held {
        let fresh = || Held {
            level,
            version,
            paid: 0,
            next: None,
        };
        let index = match self.held.iter().position(|held| held.level == level) {
            Some(index) => index,
            None => {
                self.held.push(fresh());
                self.held.len() - 1
            }
        };
        let held = &mut self.held[index];
        if held.version != version {
            *held = fresh();
        }
        held
    }
}

impl Held {
    fn unused(self) -> Unused {
        let reserved = self.next.map_or(0, |(_, size)| size);
        Unused {
            level: self.level,
            version: self.version,
            bytes: self.paid + reserved,
        }
    }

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
