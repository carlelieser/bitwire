use std::collections::BTreeMap;
use std::num::NonZeroU64;
use std::time::Instant;

use super::credit::Unused;
use crate::version::Version;
use bw_core::bandwidth::{Bucket, piece};
use bw_core::ids::{JobId, QueueId};

pub(super) struct Tree {
    pub global: Bucket,
    /// Kept while their queue exists, limited or not, so a piece reserved
    /// under one limit is never owed again under the next.
    pub queues: BTreeMap<QueueId, Bucket>,
    pub jobs: BTreeMap<JobId, Member>,
}

pub(super) struct Member {
    pub queue: QueueId,
    pub bucket: Bucket,
    /// An ending transfer may outlive the start of the next.
    pub transfers: usize,
    pub waits: u64,
    /// Counts the changes to the levels above the job: what it paid under
    /// another count is void, and its waiting pieces look again on each.
    pub version: Version,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Global,
    Queue(QueueId),
    Job(JobId),
}

impl Tree {
    pub fn levels(&self, job: JobId) -> impl Iterator<Item = Level> {
        let member = self.jobs.get(&job);
        let queue = member.map(|member| Level::Queue(member.queue));
        let own = member.map(|_| Level::Job(job));
        std::iter::once(Level::Global).chain(queue).chain(own)
    }

    pub fn has_rate(&self) -> bool {
        let is_queue_limited = self.queues.values().any(|queue| queue.rate().is_some());
        let is_job_limited = self.jobs.values().any(|member| member.bucket.rate().is_some());
        self.global.rate().is_some() || is_queue_limited || is_job_limited
    }

    pub fn piece(&self, job: JobId) -> Option<u64> {
        let rates = self.levels(job).filter_map(|level| self.bucket(level)?.rate());
        rates.min().map(piece)
    }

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

    pub fn under(&self, level: Level) -> impl Iterator<Item = (&JobId, &Member)> {
        self.jobs.iter().filter(move |(id, member)| match level {
            Level::Global => true,
            Level::Queue(queue) => member.queue == queue,
            Level::Job(own) => **id == own,
        })
    }

    pub fn version(&self, job: JobId) -> Option<u64> {
        self.jobs.get(&job).map(|member| member.version.get())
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

pub(super) fn set(bucket: &mut Bucket, rate: Option<u64>, now: Instant) -> bool {
    let rate = rate.and_then(NonZeroU64::new);
    if bucket.rate() == rate {
        return false;
    }
    bucket.set_rate(rate, now);
    true
}
