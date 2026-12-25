//! One engine's store: the shared memory store behind the engine's fence,
//! with the gates the model closes and the transactions it refuses, each
//! transaction noted in the ledger as it lands.

use std::sync::{Arc, Mutex};

use bw_core::ids::JobId;
use bw_core::ports::{Committed, StateError, StateErrorKind, StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;

use super::fence::{Fence, Gate, Gates};
use super::ledger::{Entry, Ledger};

/// The transactions the store refuses, as a failing disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A removal's or a restore's: one that takes `job` off the list, or
    /// puts its log back.
    RemovalOf(JobId),
    /// The job's own transfer's: one that stores its row with its log.
    TransferOf(JobId),
    /// One that only clears file work removals owed, the job's among it.
    ClearOnly(JobId),
}

impl Refusal {
    fn refuses(self, writes: &[StateWrite]) -> bool {
        writes.iter().any(|write| match (self, write) {
            (Self::RemovalOf(job), StateWrite::DeleteJob(id) | StateWrite::PutLog { job: id, .. }) => {
                *id == job
            }
            (Self::TransferOf(job), StateWrite::AppendLog { job: id, .. }) => *id == job,
            (Self::ClearOnly(job), StateWrite::DeleteRemovalWork(id)) => *id == job && is_clear_only(writes),
            _ => false,
        })
    }
}

fn is_clear_only(writes: &[StateWrite]) -> bool {
    writes
        .iter()
        .all(|write| matches!(write, StateWrite::DeleteRemovalWork(_)))
}

/// What every engine of a sequence shares: the store, the ledger, the
/// gates, and the refusals.
#[derive(Clone)]
pub struct Shared {
    pub inner: Arc<MemoryState>,
    pub ledger: Arc<Ledger>,
    pub gates: Arc<Gates>,
    pub refusal: Arc<Mutex<Option<Refusal>>>,
}

pub struct ModelStore {
    pub shared: Shared,
    pub fence: Arc<Fence>,
}

impl ModelStore {
    pub(super) async fn commit_now(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError> {
        let is_batch = writes
            .iter()
            .any(|write| matches!(write, StateWrite::DeleteJob(_) | StateWrite::PutLog { .. }));
        match is_batch {
            true => self.fence.alive("a removal's or a restore's commit").await,
            false => self.fence.still().await,
        }
        let refusal = *self.shared.refusal.lock().expect("refusal");
        if refusal.is_some_and(|refusal| refusal.refuses(&writes)) {
            let tx = Entry::Tx {
                writes,
                is_refused: true,
            };
            self.shared.ledger.note(tx);
            return Err(StateError::new(StateErrorKind::Io, "disk I/O error"));
        }
        let is_removal = writes
            .iter()
            .any(|write| matches!(write, StateWrite::DeleteJob(_)));
        let committed = self.shared.inner.commit(writes.clone()).await?;
        self.shared.ledger.note(Entry::Tx {
            writes,
            is_refused: false,
        });
        if is_removal {
            let ledger = &self.shared.ledger;
            let held = || ledger.note(Entry::Held("after removal", None));
            self.shared.gates.pass(Gate::AfterRemoval, held).await;
        }
        self.fence.still().await;
        Ok(committed)
    }

    /// A read of the jobs of `ids`, held when a gate waits for one of them.
    pub(super) async fn read_of<T>(&self, ids: &[JobId], read: impl Future<Output = T>) -> T {
        self.fence.still().await;
        let read = read.await;
        let gates: Vec<Gate> = ids.iter().map(|id| Gate::ReadOf(*id)).collect();
        self.shared.gates.pass_any(&gates).await;
        self.fence.still().await;
        read
    }

    /// Any other read, behind the fence alone.
    pub(super) async fn read<T>(&self, read: impl Future<Output = T>) -> T {
        self.fence.still().await;
        let read = read.await;
        self.fence.still().await;
        read
    }

    pub(super) async fn queues_read<T>(&self, read: impl Future<Output = T>) -> T {
        self.fence.still().await;
        let read = read.await;
        self.shared.gates.pass(Gate::Queues, || {}).await;
        self.fence.still().await;
        read
    }
}

impl Shared {
    pub fn store(&self, fence: &Arc<Fence>) -> Arc<dyn StatePort> {
        Arc::new(ModelStore {
            shared: self.clone(),
            fence: Arc::clone(fence),
        })
    }
}
