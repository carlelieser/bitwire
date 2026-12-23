//! The engine calls a sequence has made, each numbered and on a task of its
//! own, so a later step can land while one waits at a gate. Each notes in
//! the ledger when it began and when it answered, on the engine's clock.

use super::det::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use bw_app::{AppError, Bulk, Data, Group, RemovedJobs, Restored};
use bw_core::ids::{JobId, RemovalId};
use bw_core::ports::JobRecord;
use tokio::task::JoinHandle;

use super::ledger::{Entry, Ledger};

/// What a call asked.
#[derive(Clone, Debug)]
pub enum Kind {
    Remove {
        ids: Vec<JobId>,
        data: Data,
        expect: Option<Group>,
        into: Option<RemovalId>,
    },
    Restore(RemovalId),
    Pause,
    PauseAll,
    Resume(JobId),
    Update {
        job: JobId,
        is_marked: bool,
    },
    /// An add of a link, as the person adds the same file again.
    Add(String),
    /// Adds the user category for `.mp4` files, or drops it.
    Clips(bool),
    Stop,
}

/// What a call answered.
#[derive(Debug)]
pub enum Reply {
    Removed(Box<Result<RemovedJobs, AppError>>),
    Restored(Box<Result<Restored, AppError>>),
    /// The model reads a pause's effect in the store.
    Paused,
    PausedAll(Result<Bulk<JobRecord>, AppError>),
    Resumed,
    Updated(Box<Result<JobRecord, AppError>>),
    Added(Box<Result<JobRecord, AppError>>),
    Patched(Result<(), AppError>),
    Stopped,
}

struct Call {
    kind: Kind,
    task: JoinHandle<()>,
}

#[derive(Default)]
pub struct Calls {
    live: HashMap<usize, Call>,
    replies: Arc<Mutex<HashMap<usize, Reply>>>,
    next: usize,
}

impl Calls {
    /// Starts `work` as call `n`, the number returned.
    pub fn spawn(
        &mut self,
        kind: Kind,
        ledger: &Arc<Ledger>,
        work: impl Future<Output = Reply> + Send + 'static,
    ) -> usize {
        let n = self.next;
        self.next += 1;
        let (ledger, replies) = (Arc::clone(ledger), Arc::clone(&self.replies));
        let task = tokio::spawn(async move {
            ledger.note(Entry::Began(n));
            let reply = work.await;
            replies.lock().expect("replies").insert(n, reply);
            ledger.note(Entry::Answered(n));
        });
        self.live.insert(n, Call { kind, task });
        n
    }

    /// The reply of call `n`, once it answered; the call is no longer live.
    pub fn take_reply(&mut self, n: usize) -> Option<(Kind, Reply)> {
        let reply = self.replies.lock().expect("replies").remove(&n)?;
        self.live.remove(&n).map(|call| (call.kind, reply))
    }

    /// Drops the `index`th call still live, as a client that goes away;
    /// the number of the call dropped.
    pub fn drop_one(&mut self, index: usize) -> Option<usize> {
        // A stop is the host's, which no client can walk away from.
        let droppable = self
            .live
            .iter()
            .filter(|(_, call)| !matches!(call.kind, Kind::Stop));
        let mut numbers: Vec<usize> = droppable.map(|(n, _)| *n).collect();
        numbers.sort_unstable();
        let n = *numbers.get(index % numbers.len().max(1))?;
        let call = self.live.remove(&n)?;
        call.task.abort();
        Some(n)
    }

    /// Drops every call: their process ended.
    pub fn drop_all(&mut self) -> Vec<usize> {
        let numbers: Vec<usize> = self.live.keys().copied().collect();
        for (_, call) in self.live.drain() {
            call.task.abort();
        }
        numbers
    }

    pub fn live(&self) -> impl Iterator<Item = (usize, &Kind)> {
        self.live.iter().map(|(n, call)| (*n, &call.kind))
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
}
