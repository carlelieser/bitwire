//! Who holds and who wants a cap's places (FEATURES F-2.1, ARCHITECTURE
//! §7.2): while a job that wants a place holds none, no job that holds one
//! takes more, so the next place to come free goes to the job without.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use bw_core::ids::JobId;
use tokio::sync::watch;

/// The jobs under one cap.
#[derive(Default)]
pub(super) struct Shares {
    ledger: Mutex<Ledger>,
    /// Bumped at every change, so each job looks again.
    changes: watch::Sender<u64>,
}

#[derive(Default)]
struct Ledger {
    /// Places each job holds.
    held: HashMap<JobId, usize>,
    /// Each job's claims: waits for a place, or the time between its probe
    /// and its first connection.
    wanting: HashMap<JobId, usize>,
}

impl Ledger {
    /// Jobs other than `job` that want a place and hold none.
    fn starving(&self, job: JobId) -> usize {
        let is_starving = |other: &&JobId| **other != job && !self.held.contains_key(*other);
        self.wanting.keys().filter(is_starving).count()
    }
}

/// A job's claims on a place under each of its caps, until dropped.
pub(crate) struct Claims {
    pub(super) _claims: Vec<Claim>,
}

/// Wakes a job each time who holds or wants its caps' places changes.
pub(crate) struct Pressure {
    pub(super) host: Option<watch::Receiver<u64>>,
    pub(super) global: watch::Receiver<u64>,
}

impl Pressure {
    pub async fn changed(&mut self) {
        let Self { host, global } = self;
        let host = async {
            match host {
                Some(host) => host.changed().await,
                None => std::future::pending().await,
            }
        };
        // A cap's shares live while its caps do, so neither change fails.
        let changed = tokio::select! {
            biased;
            changed = host => changed,
            changed = global.changed() => changed,
        };
        changed.expect("a cap's shares live while its caps do");
    }
}

/// A job's claim on a place, until dropped.
pub(super) struct Claim {
    shares: Arc<Shares>,
    job: JobId,
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.shares
            .edit(|ledger| count_down(&mut ledger.wanting, self.job));
    }
}

impl Shares {
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    pub fn claim(self: &Arc<Self>, job: JobId) -> Claim {
        self.edit(|ledger| *ledger.wanting.entry(job).or_default() += 1);
        Claim {
            shares: Arc::clone(self),
            job,
        }
    }

    pub fn took(&self, job: JobId) {
        self.edit(|ledger| *ledger.held.entry(job).or_default() += 1);
    }

    pub fn returned(&self, job: JobId) {
        self.edit(|ledger| count_down(&mut ledger.held, job));
    }

    /// Whether `job` holds more than `keeping` places while more jobs that
    /// want one hold none than the `free` places cover, so it takes no
    /// more and lets go of any more it got.
    pub fn is_held_back(&self, job: JobId, free: usize, keeping: usize) -> bool {
        let ledger = self.lock();
        let held = ledger.held.get(&job).copied().unwrap_or_default();
        held > keeping && ledger.starving(job) > free
    }

    fn edit(&self, change: impl FnOnce(&mut Ledger)) {
        change(&mut self.lock());
        self.changes.send_modify(|version| *version += 1);
    }

    fn lock(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().expect("cap shares lock")
    }
}

/// One fewer for `job`, forgetting it at none.
fn count_down(counts: &mut HashMap<JobId, usize>, job: JobId) {
    if let Some(count) = counts.get_mut(&job) {
        *count -= 1;
        if *count == 0 {
            counts.remove(&job);
        }
    }
}
