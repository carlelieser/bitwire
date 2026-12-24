//! The limiter's buckets, and the jobs whose transfers run under them.

use std::collections::BTreeMap;
use std::num::NonZeroU64;
use std::time::Instant;

use bw_core::bandwidth::{Bucket, piece};
use bw_core::ids::{JobId, QueueId};
use tokio::sync::watch;

use super::credit::Unused;

pub(super) struct Tree {
    pub global: Bucket,
    /// Kept while their queue exists, limited or not, so a piece reserved
    /// under one limit is never owed again under the next.
    pub queues: BTreeMap<QueueId, Bucket>,
    pub jobs: BTreeMap<JobId, Member>,
}

/// A job whose transfer runs.
pub(super) struct Member {
    pub queue: QueueId,
    /// The job's own limit, the level under its queue's; it moves with
    /// the job.
    pub bucket: Bucket,
    /// Transfers of the job not yet dropped; an ending one may outlive
    /// the start of the next.
    pub transfers: usize,
    /// How many times a piece of it waited for a bucket.
    pub waits: u64,
    /// Counts the changes to the levels above the job: what it paid under
    /// another count is void, and its waiting pieces look again on each.
    pub version: watch::Sender<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Global,
    Queue(QueueId),
    Job(JobId),
}

impl Tree {
    /// The buckets above `job`'s connections: the engine's, its queue's,
    /// then its own.
    pub fn levels(&self, job: JobId) -> impl Iterator<Item = Level> {
        let member = self.jobs.get(&job);
        let queue = member.map(|member| Level::Queue(member.queue));
        let own = member.map(|_| Level::Job(job));
        std::iter::once(Level::Global).chain(queue).chain(own)
    }

    /// Whether any bucket has a rate.
    pub fn has_rate(&self) -> bool {
        let is_queue_limited = self.queues.values().any(|queue| queue.rate().is_some());
        let is_job_limited = self.jobs.values().any(|member| member.bucket.rate().is_some());
        self.global.rate().is_some() || is_queue_limited || is_job_limited
    }

    /// The most of a chunk of `job` that may pass at once: a piece of the
    /// tightest bucket above it; `None` when none has a rate.
    pub fn piece(&self, job: JobId) -> Option<u64> {
        let rates = self.levels(job).filter_map(|level| self.bucket(level)?.rate());
        rates.min().map(piece)
    }

    /// What `job` gets of each limited bucket above it, the smallest, in
    /// bytes per second; `None` without a limit. Its own bucket is its
    /// alone.
    pub fn share(&self, job: JobId) -> Option<u64> {
        let shares = self.levels(job).filter_map(|level| {
            let rate = self.bucket(level)?.rate()?.get();
            Some(self.split(rate, level))
        });
        shares.min()
    }

    /// What a job under `level` gets of its `rate` when each job takes an
    /// even share or its own limit, whichever is less, and what one leaves
    /// goes to the others.
    fn split(&self, rate: u64, level: Level) -> u64 {
        let mut takes: Vec<u64> = self
            .under(level)
            .map(|(_, member)| member.bucket.rate().map_or(u64::MAX, NonZeroU64::get))
            .collect();
        takes.sort_unstable();
        let (mut left, mut sharing) = (rate, takes.len() as u64);
        for take in takes {
            if take >= left / sharing {
                break;
            }
            left -= take;
            sharing -= 1;
        }
        left / sharing.max(1)
    }

    /// The jobs whose transfers pass under `level`'s bucket.
    pub fn under(&self, level: Level) -> impl Iterator<Item = (&JobId, &Member)> {
        self.jobs.iter().filter(move |(id, member)| match level {
            Level::Global => true,
            Level::Queue(queue) => member.queue == queue,
            Level::Job(own) => **id == own,
        })
    }

    /// The count of changes to the levels above `job`, while it runs.
    pub fn version(&self, job: JobId) -> Option<u64> {
        self.jobs.get(&job).map(|member| *member.version.borrow())
    }

    pub fn bucket(&self, level: Level) -> Option<&Bucket> {
        match level {
            Level::Global => Some(&self.global),
            Level::Queue(queue) => self.queues.get(&queue),
            Level::Job(job) => self.jobs.get(&job).map(|member| &member.bucket),
        }
    }

    fn bucket_mut(&mut self, level: Level) -> Option<&mut Bucket> {
        match level {
            Level::Global => Some(&mut self.global),
            Level::Queue(queue) => self.queues.get_mut(&queue),
            Level::Job(job) => self.jobs.get_mut(&job).map(|member| &mut member.bucket),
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
            let bucket = self.bucket_mut(level);
            if let Some(bucket) = bucket.filter(|bucket| bucket.version() == version) {
                bucket.give_back(bytes);
            }
        }
    }

    /// The buckets above `job`'s connections that have a rate.
    pub fn limited(&mut self, job: JobId) -> Vec<(Level, &mut Bucket)> {
        let member = self.jobs.get_mut(&job);
        let queue = member.as_ref().map(|member| member.queue);
        let global = std::iter::once((Level::Global, &mut self.global));
        let queue = queue.and_then(|queue| Some((Level::Queue(queue), self.queues.get_mut(&queue)?)));
        let own = member.map(|member| (Level::Job(job), &mut member.bucket));
        let buckets = global.chain(queue).chain(own);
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
