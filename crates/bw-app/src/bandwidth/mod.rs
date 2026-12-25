//! Each chunk passes a piece at a time once every bucket above it has
//! earned it, so the tightest decides. A job's connections take turns, so
//! jobs share a bucket evenly however many connections each runs.

mod credit;
mod paced;
#[cfg(test)]
mod tests;
mod tree;
mod turns;

use std::collections::BTreeMap;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bw_core::bandwidth::Bucket;
use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{ClockPort, JobRecord};

use self::credit::Credit;
pub(crate) use self::paced::{Pace, Paced};
use self::tree::{Level, Member, Tree, set};
use self::turns::Quantum;
use crate::version::{Changes, Version};

pub(crate) struct Bandwidth {
    clock: Arc<dyn ClockPort>,
    tree: Mutex<Tree>,
    /// Lets chunks pass without taking the lock until a bucket has a rate.
    is_limited: AtomicBool,
}

impl Bandwidth {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        let tree = Tree {
            global: Bucket::new(None, clock.now()),
            queues: BTreeMap::new(),
            jobs: BTreeMap::new(),
        };
        Self {
            clock,
            tree: Mutex::new(tree),
            is_limited: AtomicBool::new(false),
        }
    }

    /// `None` is unlimited.
    pub fn set_global(&self, rate: Option<u64>) {
        self.change(|tree, now| set(&mut tree.global, rate, now).then_some(Level::Global));
    }

    pub fn set_queue(&self, queue: QueueId, rate: Option<u64>) {
        self.change(|tree, now| {
            let bucket = tree.queues.entry(queue).or_insert_with(|| Bucket::new(None, now));
            set(bucket, rate, now).then_some(Level::Queue(queue))
        });
    }

    /// Drops a removed queue's bucket; its jobs have moved by then.
    pub fn forget_queue(&self, queue: QueueId) {
        self.change(|tree, _| tree.queues.remove(&queue).map(|_| Level::Queue(queue)));
    }

    /// Called under the lock its commit took, so the limiter never holds an
    /// older record than the store.
    pub fn follow(&self, job: &JobRecord) {
        self.change(|tree, now| {
            let member = tree.jobs.get_mut(&job.id)?;
            let is_moved = member.queue != job.queue;
            member.queue = job.queue;
            let is_reset = set(&mut member.bucket, job.download_limit, now);
            (is_moved || is_reset).then_some(Level::Job(job.id))
        });
    }

    fn waits(&self, job: JobId) -> u64 {
        self.lock().jobs.get(&job).map_or(0, |member| member.waits)
    }

    fn most_connections(&self, job: JobId, every: Duration) -> Option<usize> {
        if !self.is_limited.load(Ordering::Acquire) {
            return None;
        }
        let tree = self.lock();
        let (share, piece) = (tree.share(job)?, tree.piece(job)?);
        let pieces = u128::from(share) * every.as_millis() / (1_000 * u128::from(piece));
        Some(usize::try_from(pieces).unwrap_or(usize::MAX).max(1))
    }

    fn join(&self, job: &JobRecord) -> Changes {
        let now = self.clock.now();
        let mut tree = self.lock();
        let member = tree.jobs.entry(job.id).or_insert_with(|| Member {
            queue: job.queue,
            bucket: Bucket::new(job.download_limit.and_then(NonZeroU64::new), now),
            transfers: 0,
            waits: 0,
            version: Version::default(),
        });
        member.transfers += 1;
        let changes = member.version.subscribe();
        self.is_limited.store(tree.has_rate(), Ordering::Release);
        drop(tree);
        self.follow(job);
        changes
    }

    fn leave(&self, job: JobId, credit: &mut Credit, spare: Quantum) {
        let mut tree = self.lock();
        if Some(spare.version) == tree.version(job) {
            credit.refund(spare.bytes);
        }
        tree.give_back(credit.take_out(|_| false));
        let Some(member) = tree.jobs.get_mut(&job) else {
            return;
        };
        member.transfers -= 1;
        if member.transfers == 0 {
            tree.jobs.remove(&job);
            self.is_limited.store(tree.has_rate(), Ordering::Release);
        }
    }

    fn has_limit(&self, job: JobId) -> bool {
        if !self.is_limited.load(Ordering::Acquire) {
            return false;
        }
        self.lock().piece(job).is_some()
    }

    /// Sizes the piece again after every wait, so a rate changed meanwhile sets it.
    async fn pass(&self, job: JobId, wanted: u64, credit: &mut Credit) -> Option<Quantum> {
        let mut changes = self.lock().jobs.get(&job)?.version.subscribe();
        loop {
            let ready = match self.settle(job, wanted, credit) {
                Ok(paid) => return paid,
                Err(ready) => ready,
            };
            self.mark_waited(job);
            let wait = ready.saturating_duration_since(self.clock.now());
            tokio::select! {
                biased;
                () = self.clock.sleep(wait) => {}
                // The job stays in the tree while its turns last, so this never closes first.
                () = changes.changed() => {}
            }
        }
    }

    fn settle(&self, job: JobId, wanted: u64, credit: &mut Credit) -> Result<Option<Quantum>, Instant> {
        let now = self.clock.now();
        let mut tree = self.lock();
        let version = tree.version(job).unwrap_or_default();
        let moved_from = credit.take_out(|level| tree.levels(job).any(|above| above == level));
        tree.give_back(moved_from);
        let Some(piece) = tree.piece(job) else {
            return Ok(None);
        };
        let bytes = piece.min(wanted);
        let mut buckets = tree.limited(job);
        match credit.settle(&mut buckets, bytes, now) {
            Some(ready) => Err(ready),
            None => Ok(Some(Quantum { version, bytes })),
        }
    }

    fn mark_waited(&self, job: JobId) {
        if let Some(member) = self.lock().jobs.get_mut(&job) {
            member.waits += 1;
        }
    }

    fn change(&self, edit: impl FnOnce(&mut Tree, Instant) -> Option<Level>) {
        let now = self.clock.now();
        let mut tree = self.lock();
        let Some(level) = edit(&mut tree, now) else {
            return;
        };
        self.is_limited.store(tree.has_rate(), Ordering::Release);
        for (_, member) in tree.under(level) {
            member.version.bump();
        }
        drop(tree);
    }

    fn lock(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().expect("bandwidth lock")
    }
}
