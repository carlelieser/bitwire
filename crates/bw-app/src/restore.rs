//! `job.restore`: Undo for `job.remove` (FEATURES §5.1 "Confirmation
//! dialogs"), bringing removed jobs back where they were, in batches of
//! [`BATCH`], each stored in one transaction. A batch's records leave the
//! removal only as it is stored, so the jobs not back yet keep their
//! names, and a call that failed midway brings back the rest when made
//! again with the same id (ARCHITECTURE §9.2).

use std::collections::HashSet;

use bw_core::ids::{QueueId, RemovalId};
use bw_core::job::State;
use bw_core::path::TargetPath;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite, Trashed};
use bw_core::scheduler::holds_slot;

use crate::removals::Files;
use crate::undo::{Removed, Restored};
use crate::{AppError, Engine, category, jobs};

impl Engine {
    /// Brings back the jobs of removal `id` where they were in their queues,
    /// with their files from the Trash. A job that was running queues again;
    /// one whose queue is gone joins the default queue. When a batch after
    /// the first fails, what came back is returned with the failure and
    /// what remains. The removal stays open while the call runs, and its
    /// window starts again as it ends with jobs left.
    pub async fn restore(&self, id: RemovalId) -> Result<Restored, AppError> {
        let using = self.use_undo(id)?;
        let mut restored = Restored::default();
        loop {
            match self.restore_whole(id).await {
                Ok(Some(batch)) => {
                    restored.jobs.extend(batch.jobs);
                    restored.files_not_restored.extend(batch.files_not_restored);
                }
                Ok(None) => break,
                Err(error) => {
                    restored.failure = Some(error);
                    break;
                }
            }
        }
        restored.remaining = self.core.shared.removals.left(id);
        drop(using);
        match restored.failure.take() {
            Some(error) if restored.jobs.is_empty() => Err(error),
            None if restored.jobs.is_empty() => Err(AppError::UnknownRemoval(id)),
            failure => Ok(Restored { failure, ..restored }),
        }
    }

    /// One batch, run to its end even when the call is dropped meanwhile,
    /// and waited for by `Engine::stop`; it wakes the scheduler as it ends.
    async fn restore_whole(&self, id: RemovalId) -> Result<Option<Restored>, AppError> {
        let using = self.use_undo(id)?;
        self.whole(move |engine| async move {
            let batch = engine.restore_batch(id).await;
            drop(using);
            engine.core.kick();
            batch
        })
        .await
    }

    /// Brings the files of the first batch back first, then stores its
    /// jobs in one transaction: a crash between them leaves files in their
    /// folders and no job missing its file. `None` once nothing is held.
    /// Past a stop's bound no more files move, and only the jobs before
    /// the first one not moved come back.
    async fn restore_batch(&self, id: RemovalId) -> Result<Option<Restored>, AppError> {
        let removals = &self.core.shared.removals;
        let _one = self.core.restoring.lock().await;
        let size = self.batching().size.max(1);
        let files = removals.settled_files(id, size).await;
        if files.is_empty() {
            return Ok(None);
        }
        let mut back = HashSet::new();
        let mut files_not_restored = Vec::new();
        for (job, job_files) in &files {
            // Past a stop's bound the rest stay held, their files unknown or untouched.
            let Some(is_back) = self.untrash_all_until_stop(job_files).await else {
                break;
            };
            if is_back {
                back.insert(*job);
            } else {
                files_not_restored.push(*job);
            }
        }
        let count = back.len() + files_not_restored.len();
        if count == 0 {
            return Err(AppError::Stopping);
        }
        // A file back in its folder stays there whatever the commit does.
        removals.peek(id, count, |records| {
            let returned = records.iter_mut().filter(|one| back.contains(&one.job.id));
            returned.for_each(|one| {
                one.trashed = None;
                one.files.clear();
            });
        });
        let jobs = self.put_back(id, count).await?;
        Ok(Some(Restored {
            jobs,
            files_not_restored,
            ..Restored::default()
        }))
    }

    /// Stores the first `count` records removal `id` holds again, in one
    /// transaction, and announces their jobs. A job whose category is gone
    /// takes the one the rules give it, under the jobs lock, as when it is
    /// added.
    async fn put_back(&self, id: RemovalId, count: usize) -> Result<Vec<JobRecord>, AppError> {
        let shared = &self.core.shared;
        let jobs = &shared.jobs;
        let queues: HashSet<QueueId> = jobs.state.queues().await?.iter().map(|queue| queue.id).collect();
        let held = jobs.hold().await;
        let returning = |records: &mut [Removed]| self.returned(records, &queues);
        let mut returned = shared.removals.peek(id, count, returning);
        // A finished job comes back as if it had just completed, so the
        // retention pass does not take it straight out again.
        let placed = jobs.place_as_completed(&mut returned).await?;
        let stored = |records: &mut [Removed]| writes_of(records, &returned);
        let mut writes = shared.removals.peek(id, returned.len(), stored);
        writes.extend(placed);
        held.commit(writes).await?;
        shared.removals.take_first(id, returned.len());
        drop(held);
        for job in &returned {
            let added = DomainEvent::JobAdded {
                job: job.id,
                queue: job.queue,
            };
            jobs.events.publish(added);
        }
        Ok(returned)
    }

    /// The jobs of `records` as they come back.
    fn returned(&self, records: &[Removed], queues: &HashSet<QueueId>) -> Vec<JobRecord> {
        let settings = self.core.shared.settings.get();
        records
            .iter()
            .map(|one| {
                let mut job = returning(&one.job, queues, self.default_queue);
                category::keep_known(&mut job, &settings);
                job
            })
            .collect()
    }

    /// Whether every one of a job's files is back, within a stop's bound:
    /// `None` past it.
    async fn untrash_all_until_stop(&self, files: &Files) -> Option<bool> {
        let mut is_back = true;
        for (target, trashed) in files {
            is_back &= self.untrash_until_stop(target, trashed.as_ref()).await?;
        }
        Some(is_back)
    }

    /// [`Engine::untrash`] within a stop's bound: `None` past it, when the
    /// move never began or may still finish.
    async fn untrash_until_stop(&self, target: &TargetPath, trashed: Option<&Trashed>) -> Option<bool> {
        if !matches!(trashed, Some(Trashed::Restorable(_))) {
            return Some(self.untrash(target, trashed).await);
        }
        if self.is_past_stop_bound() {
            return None;
        }
        self.until_stop(self.untrash(target, trashed)).await
    }

    /// Whether the job's file is in its folder, or never went to the Trash.
    async fn untrash(&self, target: &TargetPath, trashed: Option<&Trashed>) -> bool {
        let storage = &self.core.shared.storage;
        match trashed {
            None => true,
            Some(Trashed::Final) => false,
            Some(Trashed::Restorable(trashed)) => storage.restore(trashed, target).await.is_ok(),
        }
    }
}

/// The job as it comes back: in a queue that exists, and queued again if
/// its removal stopped it mid-run, without the failure it waited to retry.
fn returning(job: &JobRecord, queues: &HashSet<QueueId>, default_queue: QueueId) -> JobRecord {
    let mut job = job.clone();
    if !queues.contains(&job.queue) {
        job.queue = default_queue;
    }
    if holds_slot(job.state) {
        job.state = State::Queued;
        job.started_at = None;
        job.retry_at = None;
        job.forget_failure();
    }
    job
}

/// The writes that store each job of `returned` with the rest of its record.
fn writes_of(records: &[Removed], returned: &[JobRecord]) -> Vec<StateWrite> {
    records
        .iter()
        .zip(returned)
        .flat_map(|(one, job)| writes(one, job))
        .collect()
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
    // A job back owes no file work, whatever its batch left owed.
    writes.push(StateWrite::DeleteRemovalWork(job.id));
    writes
}
