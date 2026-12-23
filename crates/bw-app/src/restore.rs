//! `job.restore`: Undo for `job.remove` (FEATURES §5.1 "Confirmation
//! dialogs"), bringing removed jobs back where they were, in batches of
//! [`BATCH`], each stored in one transaction. A batch's records leave the
//! removal only as it is stored, so the jobs not back yet keep their
//! names, and a call that failed midway brings back the rest when made
//! again with the same id (ARCHITECTURE §9.2).

use std::collections::HashSet;

use bw_core::ids::{QueueId, RemovalId};
use bw_core::job::State;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite, Trashed};
use bw_core::scheduler::holds_slot;

use crate::bulk::BATCH;
use crate::undo::{Removed, Restored};
use crate::{AppError, Engine, category, jobs};

impl Engine {
    /// Brings back the jobs of removal `id` where they were in their queues,
    /// then their files from the Trash. A job that was running queues again;
    /// one whose queue is gone joins the default queue. When a batch after
    /// the first fails, what came back is returned with the failure and
    /// what remains. The removal stays open while the call runs, and its
    /// window starts again as it ends with jobs left.
    pub async fn restore(&self, id: RemovalId) -> Result<Restored, AppError> {
        let using = self.use_undo(id)?;
        let mut restored = Restored::default();
        loop {
            match self.put_back(id).await {
                Ok(None) => break,
                Ok(Some(batch)) => self.untrash_all(batch, &mut restored).await,
                Err(error) => {
                    restored.failure = Some(error);
                    break;
                }
            }
        }
        restored.remaining = self.core.shared.removals.left(id);
        drop(using);
        self.core.kick();
        match restored.failure.take() {
            Some(error) if restored.jobs.is_empty() => Err(error),
            None if restored.jobs.is_empty() => Err(AppError::UnknownRemoval(id)),
            failure => Ok(Restored { failure, ..restored }),
        }
    }

    /// Stores the first batch removal `id` still holds again, in one
    /// transaction, and announces its jobs; `None` once it holds none. A
    /// job whose category is gone takes the one the rules give it, under
    /// the jobs lock, as when it is added.
    async fn put_back(&self, id: RemovalId) -> Result<Option<Vec<(Removed, JobRecord)>>, AppError> {
        let shared = &self.core.shared;
        let jobs = &shared.jobs;
        let queues: HashSet<QueueId> = jobs.state.queues().await?.iter().map(|queue| queue.id).collect();
        let held = jobs.hold().await;
        let returning = |records: &mut [Removed]| self.returned(records, &queues);
        let (returned, writes) = shared.removals.peek(id, BATCH, returning);
        if returned.is_empty() {
            return Ok(None);
        }
        held.commit(writes).await?;
        let records = shared.removals.take_first(id, returned.len());
        drop(held);
        for job in &returned {
            let added = DomainEvent::JobAdded {
                job: job.id,
                queue: job.queue,
            };
            jobs.events.publish(added);
        }
        Ok(Some(records.into_iter().zip(returned).collect()))
    }

    /// The jobs of `records` as they come back, and the writes that store them.
    fn returned(&self, records: &[Removed], queues: &HashSet<QueueId>) -> (Vec<JobRecord>, Vec<StateWrite>) {
        let settings = self.core.shared.settings.get();
        let returned: Vec<JobRecord> = records
            .iter()
            .map(|one| {
                let mut job = returning(&one.job, queues, self.default_queue);
                category::keep_known(&mut job, &settings);
                job
            })
            .collect();
        let writes = records
            .iter()
            .zip(&returned)
            .flat_map(|(one, job)| writes(one, job))
            .collect();
        (returned, writes)
    }

    /// Brings back from the Trash the files of a batch back on the list.
    async fn untrash_all(&self, batch: Vec<(Removed, JobRecord)>, restored: &mut Restored) {
        for (removed, job) in batch {
            if !self.untrash(&removed).await {
                restored.files_not_restored.push(job.id);
            }
            restored.jobs.push(job);
        }
    }

    /// Whether the job's file is out of the Trash, or never went there.
    async fn untrash(&self, removed: &Removed) -> bool {
        let storage = &self.core.shared.storage;
        match &removed.trashed {
            None => true,
            Some(Trashed::Final) => false,
            Some(Trashed::Restorable(trashed)) => storage.restore(trashed, &removed.target).await.is_ok(),
        }
    }
}

/// The job as it comes back: in a queue that exists, and queued again if
/// its removal stopped it mid-run.
fn returning(job: &JobRecord, queues: &HashSet<QueueId>, default_queue: QueueId) -> JobRecord {
    let mut job = job.clone();
    if !queues.contains(&job.queue) {
        job.queue = default_queue;
    }
    if holds_slot(job.state) {
        job.state = State::Queued;
        job.started_at = None;
        job.retry_at = None;
    }
    job
}

fn writes(removed: &Removed, job: &JobRecord) -> Vec<StateWrite> {
    // The removal deleted the job's checksums with it.
    let mut writes = jobs::stored(job, &[]);
    writes.extend(removed.resources.iter().cloned().map(StateWrite::PutResource));
    writes.extend(removed.stored.iter().cloned());
    writes.push(StateWrite::PutLog {
        job: job.id,
        entries: removed.log.clone(),
    });
    writes
}
