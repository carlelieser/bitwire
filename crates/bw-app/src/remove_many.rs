use std::collections::HashSet;

use bw_core::ids::{JobId, RemovalId};
use bw_core::ports::StorageErrorKind;

use crate::bulk::{self, Batches, Bulk, Refused};
use crate::remove::Removal;
use crate::remove_batch::{BatchRemoved, Removing};
use crate::{AppError, Data, Engine};

#[derive(Debug, Default)]
pub struct RemovedJobs {
    pub jobs: Bulk<JobId>,
    pub undo: Option<RemovalId>,
    pub trashed: usize,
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
    /// Undo holds each batch from its commit, so a call cut short keeps what
    /// it removed.
    pub async fn remove_jobs(&self, ids: &[JobId], removal: Removal) -> Result<RemovedJobs, AppError> {
        self.remove_jobs_into(ids, removal, None).await
    }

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
        let mut removed: RemovedJobs =
            bulk::run(&ids, self.batching(), |batch| self.remove_whole(batch, removing)).await?;
        removed.undo = undo.finish();
        Ok(removed)
    }

    pub async fn forget_jobs(&self, ids: &[JobId]) -> Result<Bulk<JobId>, AppError> {
        let mut traces = Vec::new();
        for id in ids {
            if let Ok(job) = self.core.shared.jobs.get(*id).await {
                traces.push(crate::forget_log::trace_of(&job));
            }
        }
        let undo = self.open_undo(true);
        let removing = Removing {
            removal: Removal {
                data: Data::KeepFinished,
                expect: None,
            },
            undo: undo.id,
        };
        let removed: RemovedJobs =
            bulk::run(ids, self.batching(), |batch| self.remove_whole(batch, removing)).await?;
        // Ending a final removal forgets it.
        drop(undo);
        if !removed.jobs.done.is_empty() {
            self.core.shared.jobs.state.purge().await?;
        }
        let traces: Vec<_> = traces
            .into_iter()
            .filter(|trace| removed.jobs.done.contains(&trace.id))
            .collect();
        crate::forget_log::scrub(self.core.shared.data_dir.as_deref(), &traces);
        Ok(removed.jobs)
    }

    /// Runs to its end even when the call is dropped, so what it removes keeps
    /// its Undo.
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
