//! `job.restore`: Undo for `job.remove` (FEATURES §5.1 "Confirmation
//! dialogs"), bringing removed jobs back where they were.

use std::collections::HashSet;

use bw_core::ids::{QueueId, RemovalId};
use bw_core::job::State;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite, Trashed};
use bw_core::scheduler::holds_slot;

use crate::undo::{Removed, Restored};
use crate::{AppError, Engine, category, jobs};

impl Engine {
    /// Brings back the jobs of removal `id` where they were in their queues,
    /// then their files from the Trash. A job that was running queues again;
    /// one whose queue is gone joins the default queue.
    pub async fn restore(&self, id: RemovalId) -> Result<Restored, AppError> {
        let shared = &self.core.shared;
        let now = shared.jobs.clock.now();
        let held = shared
            .removals
            .take(id, now)
            .ok_or(AppError::UnknownRemoval(id))?;
        let jobs = match self.put_back(&held.jobs).await {
            Ok(jobs) => jobs,
            Err(error) => {
                shared.removals.hold(id, held);
                return Err(error);
            }
        };
        self.core.kick();
        let mut files_not_restored = Vec::new();
        for removed in &held.jobs {
            if !self.untrash(removed).await {
                files_not_restored.push(removed.job.id);
            }
        }
        Ok(Restored {
            jobs,
            files_not_restored,
        })
    }

    /// Stores the removed jobs again, in one batch, and announces them. A
    /// job whose category is gone takes the one the rules give it, under
    /// the jobs lock, as when it is added.
    async fn put_back(&self, removed: &[Removed]) -> Result<Vec<JobRecord>, AppError> {
        let shared = &self.core.shared;
        let jobs = &shared.jobs;
        let queues: HashSet<QueueId> = jobs.state.queues().await?.iter().map(|queue| queue.id).collect();
        let held = jobs.hold().await;
        let settings = shared.settings.get();
        let returned: Vec<JobRecord> = removed
            .iter()
            .map(|one| {
                let mut job = returning(&one.job, &queues, self.default_queue);
                category::keep_known(&mut job, &settings);
                job
            })
            .collect();
        let writes = removed
            .iter()
            .zip(&returned)
            .flat_map(|(one, job)| writes(one, job));
        held.commit(writes.collect()).await?;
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
