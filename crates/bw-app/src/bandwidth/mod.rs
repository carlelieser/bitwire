//! The download limiter (ARCHITECTURE §7.4): a bucket for the engine and
//! one for each queue. Each chunk a job's connections read passes on a
//! piece at a time, once every bucket above the job has earned it, so the
//! tightest one decides. A job's connections take turns, so jobs share a
//! bucket evenly however many connections each runs. Rates change at once,
//! for pieces already waiting too.

mod credit;
mod paced;

use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use bw_core::bandwidth::{Bucket, piece};
use bw_core::ids::{JobId, QueueId};
use bw_core::ports::ClockPort;
use tokio::sync::watch;

use self::credit::Credit;
pub(crate) use self::paced::Paced;

pub(crate) struct Bandwidth {
    clock: Arc<dyn ClockPort>,
    tree: Mutex<Tree>,
    /// Whether any bucket has a rate; until one does, chunks pass without
    /// taking the lock.
    is_limited: AtomicBool,
    /// Moves on with every rate change, so waiting pieces look again.
    changed: watch::Sender<u64>,
}

struct Tree {
    global: Bucket,
    /// Kept while their queue exists, limited or not, so a piece reserved
    /// under one limit is never owed again under the next.
    queues: HashMap<QueueId, Bucket>,
    jobs: HashMap<JobId, Member>,
}

/// A job whose transfer runs.
struct Member {
    queue: QueueId,
    /// Transfers of the job not yet dropped; an ending one may outlive
    /// the start of the next.
    transfers: usize,
    /// A piece of it waited for a bucket.
    has_waited: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Global,
    Queue(QueueId),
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

    /// Whether a piece of the job's running transfer waited for a bucket.
    pub fn has_waited(&self, job: JobId) -> bool {
        self.lock().jobs.get(&job).is_some_and(|member| member.has_waited)
    }

    fn join(&self, job: JobId, queue: QueueId) {
        let mut tree = self.lock();
        let member = tree.jobs.entry(job).or_insert(Member {
            queue,
            transfers: 0,
            has_waited: false,
        });
        member.transfers += 1;
    }

    fn leave(&self, job: JobId) {
        let mut tree = self.lock();
        let Some(member) = tree.jobs.get_mut(&job) else {
            return;
        };
        member.transfers -= 1;
        if member.transfers == 0 {
            tree.jobs.remove(&job);
        }
    }

    /// The most of a chunk of `job` that may pass at once: a piece of the
    /// tightest bucket above it; `None` when none has a rate.
    fn piece(&self, job: JobId) -> Option<u64> {
        if !self.is_limited.load(Ordering::Acquire) {
            return None;
        }
        let tree = self.lock();
        let rates = tree.levels(job).filter_map(|level| tree.bucket(level)?.rate());
        rates.min().map(piece)
    }

    /// Waits until `bytes` of `job` are paid for in every bucket above it.
    async fn pass(&self, job: JobId, bytes: u64, credit: &mut Credit) {
        let mut changes = self.changed.subscribe();
        loop {
            let now = self.clock.now();
            let Some(ready) = self.settle(job, bytes, credit, now) else {
                return;
            };
            self.mark_waited(job);
            tokio::select! {
                () = self.clock.sleep(ready.saturating_duration_since(now)) => {}
                // The limiter outlives every stream, so its sender never closes first.
                _ = changes.changed() => {}
            }
        }
    }

    fn settle(&self, job: JobId, bytes: u64, credit: &mut Credit, now: Instant) -> Option<Instant> {
        let mut tree = self.lock();
        credit.renew(*self.changed.borrow());
        let mut buckets = tree.limited(job);
        credit.settle(&mut buckets, bytes, now)
    }

    fn mark_waited(&self, job: JobId) {
        if let Some(member) = self.lock().jobs.get_mut(&job) {
            member.has_waited = true;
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
        let is_limited =
            tree.global.rate().is_some() || tree.queues.values().any(|queue| queue.rate().is_some());
        self.is_limited.store(is_limited, Ordering::Release);
        // Bumped under the lock, so no piece sees the new rates with the old version.
        self.changed.send_modify(|version| *version += 1);
        drop(tree);
    }

    fn lock(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().expect("bandwidth lock")
    }
}

impl Tree {
    /// The buckets above `job`: the engine's, then its queue's.
    fn levels(&self, job: JobId) -> impl Iterator<Item = Level> {
        let queue = self.jobs.get(&job).map(|member| Level::Queue(member.queue));
        std::iter::once(Level::Global).chain(queue)
    }

    fn bucket(&self, level: Level) -> Option<&Bucket> {
        match level {
            Level::Global => Some(&self.global),
            Level::Queue(queue) => self.queues.get(&queue),
        }
    }

    /// The buckets above `job` that have a rate.
    fn limited(&mut self, job: JobId) -> Vec<(Level, &mut Bucket)> {
        let queue = self.jobs.get(&job).map(|member| member.queue);
        let global = std::iter::once((Level::Global, &mut self.global));
        let queue = queue.and_then(|queue| Some((Level::Queue(queue), self.queues.get_mut(&queue)?)));
        let buckets = global.chain(queue);
        buckets.filter(|(_, bucket)| bucket.rate().is_some()).collect()
    }
}

/// Sets `bucket`'s rate; false when it already had it.
fn set(bucket: &mut Bucket, rate: Option<u64>, now: Instant) -> bool {
    let rate = rate.and_then(NonZeroU64::new);
    if bucket.rate() == rate {
        return false;
    }
    bucket.set_rate(rate, now);
    true
}
