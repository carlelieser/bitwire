//! The download limiter (ARCHITECTURE §7.4): a bucket for the engine, one
//! for each queue, and one for each running job. Each chunk a job's
//! connections read passes on a piece at a time, once every bucket above
//! them has earned it, so the tightest one decides. A job's connections take turns, so jobs share a
//! bucket evenly however many connections each runs. Rates change at once,
//! for pieces already waiting too.

mod credit;
mod paced;
mod tree;
mod turns;

use std::collections::HashMap;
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
use self::tree::{Member, Tree, set};
use self::turns::Quantum;

pub(crate) struct Bandwidth {
    clock: Arc<dyn ClockPort>,
    tree: Mutex<Tree>,
    /// Whether any bucket has a rate; until one does, chunks pass without
    /// taking the lock.
    is_limited: AtomicBool,
    /// Moves on with every rate change, so waiting pieces look again.
    changed: watch::Sender<u64>,
}

impl Bandwidth {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        let tree = Tree {
            global: Bucket::new(None, clock.now()),
            queues: HashMap::new(),
            jobs: HashMap::new(),
        };
        Self {
            clock,
            tree: Mutex::new(tree),
            is_limited: AtomicBool::new(false),
            changed: watch::Sender::new(0),
        }
    }

    /// `limits.download`, in bytes per second; `None` is unlimited.
    pub fn set_global(&self, rate: Option<u64>) {
        self.change(|tree, now| set(&mut tree.global, rate, now));
    }

    pub fn set_queue(&self, queue: QueueId, rate: Option<u64>) {
        self.change(|tree, now| {
            let bucket = tree.queues.entry(queue).or_insert_with(|| Bucket::new(None, now));
            set(bucket, rate, now)
        });
    }

    /// Drops a removed queue's bucket; its jobs have moved by then.
    pub fn forget_queue(&self, queue: QueueId) {
        self.change(|tree, _| tree.queues.remove(&queue).is_some());
    }

    /// `job`'s own limit, in bytes per second; `None` is unlimited. Only a
    /// running job has a bucket: one that starts later takes its limit
    /// from its record.
    pub fn set_job(&self, job: JobId, rate: Option<u64>) {
        self.change(|tree, now| {
            let Some(member) = tree.jobs.get_mut(&job) else {
                return false;
            };
            set(&mut member.bucket, rate, now)
        });
    }

    /// Pieces of `job` from now on pass under `queue`'s bucket, the one
    /// waiting too.
    pub fn moved(&self, job: JobId, queue: QueueId) {
        self.change(|tree, _| {
            let Some(member) = tree.jobs.get_mut(&job).filter(|member| member.queue != queue) else {
                return false;
            };
            member.queue = queue;
            true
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

    /// Counts the rate changes; what was paid under another count is void.
    fn version(&self) -> u64 {
        *self.changed.borrow()
    }

    /// Starts a transfer of `job` under its queue and its own limit; a
    /// transfer still ending keeps the bucket it had.
    fn join(&self, job: &JobRecord) {
        let now = self.clock.now();
        let mut tree = self.lock();
        let member = tree.jobs.entry(job.id).or_insert_with(|| Member {
            queue: job.queue,
            bucket: Bucket::new(job.download_limit.and_then(NonZeroU64::new), now),
            transfers: 0,
            waits: 0,
        });
        member.transfers += 1;
        self.is_limited.store(tree.has_rate(), Ordering::Release);
    }

    /// Ends one transfer of `job`, giving back what it held, `spare` too
    /// if no rate changed since it was paid.
    fn leave(&self, job: JobId, credit: &mut Credit, spare: Quantum) {
        let mut tree = self.lock();
        if spare.version == self.version() {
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
        let mut changes = self.changed.subscribe();
        loop {
            let ready = match self.settle(job, wanted, credit) {
                Ok(paid) => return paid,
                Err(ready) => ready,
            };
            self.mark_waited(job);
            let wait = ready.saturating_duration_since(self.clock.now());
            tokio::select! {
                () = self.clock.sleep(wait) => {}
                // The limiter outlives every stream, so its sender never closes first.
                _ = changes.changed() => {}
            }
        }
    }

    /// The piece paid for now, or when the bucket still short of it will
    /// have earned enough.
    fn settle(&self, job: JobId, wanted: u64, credit: &mut Credit) -> Result<Option<Quantum>, Instant> {
        let now = self.clock.now();
        let mut tree = self.lock();
        let version = self.version();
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

    /// Applies `edit`, which says whether it changed what a piece waits
    /// for, and wakes the waiting pieces if it did.
    fn change(&self, edit: impl FnOnce(&mut Tree, Instant) -> bool) {
        let now = self.clock.now();
        let mut tree = self.lock();
        if !edit(&mut tree, now) {
            return;
        }
        self.is_limited.store(tree.has_rate(), Ordering::Release);
        self.changed.send_modify(|version| *version += 1);
        drop(tree);
    }

    fn lock(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().expect("bandwidth lock")
    }
}
