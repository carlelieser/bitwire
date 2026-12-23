//! `job.remove` and `job.forget` on jobs named by id, under the rule of
//! `crate::bulk`.

use std::collections::HashSet;

use bw_core::ids::{JobId, RemovalId};
use bw_core::ports::StorageErrorKind;

use crate::bulk::{self, Batches, Bulk, Refused};
use crate::remove::Removal;
use crate::remove_batch::{BatchRemoved, Removing};
use crate::{AppError, Data, Engine};

/// What [`Engine::remove_jobs`] did.
#[derive(Debug, Default)]
pub struct RemovedJobs {
    pub jobs: Bulk<JobId>,
    /// Brings back every removed job that can come back; `None` when none can.
    pub undo: Option<RemovalId>,
    /// How many of their files went to the Trash.
    pub trashed: usize,
    /// Removed jobs whose file would not go to the Trash, or whose part
    /// would not go, with why: it stays where it was, and Undo can bring
    /// the job back.
    pub data_kept: Vec<(JobId, StorageErrorKind)>,
}

impl Batches for RemovedJobs {
    fn extend(&mut self, other: Self) {
        self.jobs.extend(other.jobs);
        self.trashed += other.trashed;
        self.data_kept.extend(other.data_kept);
    }

    fn skip_failed(&mut self, ids: &[JobId], refused: Refused) {
        self.jobs.skip_failed(ids, refused);
    }
}

impl From<BatchRemoved> for RemovedJobs {
    fn from(batch: BatchRemoved) -> Self {
        Self {
            jobs: batch.jobs,
            undo: None,
            trashed: batch.trashed,
            data_kept: batch.data_kept,
        }
    }
}

impl Engine {
    /// Removes the jobs of `ids` as `removal` asks, a batch at a time: each
    /// batch is marked so that none of its jobs starts, stopped, and taken
    /// off the list in one transaction, and only then are its files moved
    /// to the Trash or its parts deleted. Undo holds each batch from its
    /// commit, so a call cut short keeps what it removed.
    pub async fn remove_jobs(&self, ids: &[JobId], removal: Removal) -> Result<RemovedJobs, AppError> {
        self.remove_jobs_into(ids, removal, None).await
    }

    /// Like [`Engine::remove_jobs`], adding the removed jobs to removal
    /// `into` when given, so that one Undo brings back what several calls
    /// removed; its window starts again as this call ends. A removal whose
    /// window closed is [`AppError::UnknownRemoval`], and nothing changes.
    pub async fn remove_jobs_into(
        &self,
        ids: &[JobId],
        removal: Removal,
        into: Option<RemovalId>,
    ) -> Result<RemovedJobs, AppError> {
        let undo = match into {
            Some(id) => self.use_undo(id)?,
            None => self.open_undo(false),
        };
        let removing = Removing {
            removal,
            undo: undo.id,
        };
        let mut seen = HashSet::new();
        let ids: Vec<JobId> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
        let mut removed: RemovedJobs = bulk::run(&ids, &self.core.warnings, |batch| {
            self.remove_whole(batch, removing)
        })
        .await?;
        removed.undo = undo.finish();
        Ok(removed)
    }

    /// Removes the jobs of `ids` for good, then overwrites what the store
    /// kept of them once (F-7.3).
    pub async fn forget_jobs(&self, ids: &[JobId]) -> Result<Bulk<JobId>, AppError> {
        let undo = self.open_undo(true);
        let removing = Removing {
            removal: Removal {
                data: Data::KeepFinished,
                expect: None,
            },
            undo: undo.id,
        };
        let removed: RemovedJobs = bulk::run(ids, &self.core.warnings, |batch| {
            self.remove_whole(batch, removing)
        })
        .await?;
        // Ending a final removal forgets it.
        drop(undo);
        if !removed.jobs.done.is_empty() {
            self.core.shared.jobs.state.purge().await?;
        }
        Ok(removed.jobs)
    }

    /// One batch, run to its end even when the call is dropped meanwhile;
    /// it uses the removal until it ends, so what it removes keeps its Undo.
    pub(crate) async fn remove_whole(
        &self,
        batch: &[JobId],
        removing: Removing,
    ) -> Result<RemovedJobs, AppError> {
        let batch = batch.to_vec();
        let using = self.use_undo(removing.undo)?;
        let removed = self
            .whole(move |engine| async move {
                let removed = engine.remove_batch(batch, removing).await;
                drop(using);
                removed
            })
            .await?;
        Ok(removed.into())
    }
}
