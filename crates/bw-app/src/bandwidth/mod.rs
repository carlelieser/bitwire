//! The download limiter (ARCHITECTURE §7.4): a bucket for the engine, one
//! for each queue, and one for each running job. Each chunk a job's
//! connections read passes on a piece at a time, once every bucket above
//! them has earned it, so the tightest one decides. A job's connections
//! take turns, so jobs share a bucket evenly however many connections
//! each runs. Rates change at once, for pieces already waiting too.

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
use tokio::sync::watch;

use self::credit::Credit;
pub(crate) use self::paced::{Pace, Paced};
use self::tree::{Level, Member, Tree, set};
use self::turns::Quantum;

pub(crate) struct Bandwidth {
    clock: Arc<dyn ClockPort>,
    tree: Mutex<Tree>,
    /// Whether any bucket has a rate; until one does, chunks pass without
    /// taking the lock.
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

    /// `limits.download`, in bytes per second; `None` is unlimited.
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

    /// Pieces of `job`'s running transfer from now on, the one waiting
    /// too, pass under the queue and the own limit its record has. Called
    /// under the lock its commit took, so the limiter never holds an older
    /// record than the store.
    pub fn follow(&self, job: &JobRecord) {
        self.change(|tree, now| {
            let member = tree.jobs.get_mut(&job.id)?;
            let is_moved = member.queue != job.queue;
            member.queue = job.queue;
            let is_reset = set(&mut member.bucket, job.download_limit, now);
            (is_moved || is_reset).then_some(Level::Job(job.id))
        });
    }

    /// How many times a piece of the job's running transfer waited for a
    /// bucket.
    fn waits(&self, job: JobId) -> u64 {
        self.lock().jobs.get(&job).map_or(0, |member| member.waits)
    }

    /// The most connections `job` runs under a limit so each receives a
    /// piece every `every` from its share; at least one.
    fn most_connections(&self, job: JobId, every: Duration) -> Option<usize> {
        if !self.is_limited.load(Ordering::Acquire) {
            return None;
        }
        let tree = self.lock();
        let (share, piece) = (tree.share(job)?, tree.piece(job)?);
        let pieces = u128::from(share) * every.as_millis() / (1_000 * u128::from(piece));
        Some(usize::try_from(pieces).unwrap_or(usize::MAX).max(1))
    }

    /// Starts a transfer of `job` under its queue and its own limit; a
    /// transfer still ending keeps the bucket it had, at `job`'s rate.
    /// Returns what counts the changes to the levels above the job.
    fn join(&self, job: &JobRecord) -> watch::Receiver<u64> {
        let now = self.clock.now();
        let mut tree = self.lock();
        let member = tree.jobs.entry(job.id).or_insert_with(|| Member {
            queue: job.queue,
            bucket: Bucket::new(job.download_limit.and_then(NonZeroU64::new), now),
            transfers: 0,
            waits: 0,
            version: watch::Sender::new(0),
        });
        member.transfers += 1;
        let changes = member.version.subscribe();
        self.is_limited.store(tree.has_rate(), Ordering::Release);
        drop(tree);
        self.follow(job);
        changes
    }

    /// Ends one transfer of `job`, giving back what it held, `spare` too
    /// if no level above the job changed since it was paid.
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

    /// Whether a bucket above `job` has a rate.
    fn has_limit(&self, job: JobId) -> bool {
        if !self.is_limited.load(Ordering::Acquire) {
            return false;
        }
        self.lock().piece(job).is_some()
    }

    /// Waits until one piece of `job`, of the tightest bucket above it, or
    /// `wanted` bytes if fewer, is paid for in every bucket above it, and
    /// returns it. The piece is sized again after every wait, so a rate
    /// changed meanwhile sets it; `None` once no bucket above has a rate.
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
                _ = changes.changed() => {}
            }
        }
    }

    /// The piece paid for now, or when the bucket still short of it will
    /// have earned enough.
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

    /// Applies `edit`, which names the level whose change alters what a
    /// piece waits for, if any; only the jobs under it forfeit what they
    /// paid and have their waiting pieces look again.
    fn change(&self, edit: impl FnOnce(&mut Tree, Instant) -> Option<Level>) {
        let now = self.clock.now();
        let mut tree = self.lock();
        let Some(level) = edit(&mut tree, now) else {
            return;
        };
        self.is_limited.store(tree.has_rate(), Ordering::Release);
        for (_, member) in tree.under(level) {
            member.version.send_modify(|version| *version += 1);
        }
        drop(tree);
    }

    fn lock(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().expect("bandwidth lock")
    }
}
