//! The limiter's buckets, and the jobs whose transfers run under them.

use std::collections::HashMap;
use std::num::NonZeroU64;
use std::time::Instant;

use bw_core::bandwidth::{Bucket, piece};
use bw_core::ids::{JobId, QueueId};

use super::credit::Unused;

pub(super) struct Tree {
    pub global: Bucket,
    /// Kept while their queue exists, limited or not, so a piece reserved
    /// under one limit is never owed again under the next.
    pub queues: HashMap<QueueId, Bucket>,
    pub jobs: HashMap<JobId, Member>,
}

/// A job whose transfer runs.
pub(super) struct Member {
    pub queue: QueueId,
    /// Transfers of the job not yet dropped; an ending one may outlive
    /// the start of the next.
    pub transfers: usize,
    /// How many times a piece of it waited for a bucket.
    pub waits: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Global,
    Queue(QueueId),
}

impl Tree {
    /// The buckets above `job`: the engine's, then its queue's.
    pub fn levels(&self, job: JobId) -> impl Iterator<Item = Level> {
        let queue = self.jobs.get(&job).map(|member| Level::Queue(member.queue));
        std::iter::once(Level::Global).chain(queue)
    }

    /// The most of a chunk of `job` that may pass at once: a piece of the
    /// tightest bucket above it; `None` when none has a rate.
    pub fn piece(&self, job: JobId) -> Option<u64> {
        let rates = self.levels(job).filter_map(|level| self.bucket(level)?.rate());
        rates.min().map(piece)
    }

    /// What `job` gets when every job under each limited bucket above it
    /// takes an even share, in bytes per second; `None` without a limit.
    pub fn share(&self, job: JobId) -> Option<u64> {
        let shares = self.levels(job).filter_map(|level| {
            let rate = self.bucket(level)?.rate()?.get();
            let under = self.jobs.values().filter(|member| match level {
                Level::Global => true,
                Level::Queue(queue) => member.queue == queue,
            });
            Some(rate / (under.count() as u64).max(1))
        });
        shares.min()
    }

    pub fn bucket(&self, level: Level) -> Option<&Bucket> {
        match level {
            Level::Global => Some(&self.global),
            Level::Queue(queue) => self.queues.get(&queue),
        }
    }

    /// Returns to each bucket what a job held in it under its current rate.
    pub fn give_back(&mut self, unused: Vec<Unused>) {
        for Unused {
            level,
            version,
            bytes,
        } in unused
        {
            let bucket = match level {
                Level::Global => Some(&mut self.global),
                Level::Queue(queue) => self.queues.get_mut(&queue),
            };
            if let Some(bucket) = bucket.filter(|bucket| bucket.version() == version) {
                bucket.give_back(bytes);
            }
        }
    }

    /// The buckets above `job` that have a rate.
    pub fn limited(&mut self, job: JobId) -> Vec<(Level, &mut Bucket)> {
        let queue = self.jobs.get(&job).map(|member| member.queue);
        let global = std::iter::once((Level::Global, &mut self.global));
        let queue = queue.and_then(|queue| Some((Level::Queue(queue), self.queues.get_mut(&queue)?)));
        let buckets = global.chain(queue);
        buckets.filter(|(_, bucket)| bucket.rate().is_some()).collect()
    }
}

/// Sets `bucket`'s rate; false when it already had it.
pub(super) fn set(bucket: &mut Bucket, rate: Option<u64>, now: Instant) -> bool {
    let rate = rate.and_then(NonZeroU64::new);
    if bucket.rate() == rate {
        return false;
    }
    bucket.set_rate(rate, now);
    true
}
