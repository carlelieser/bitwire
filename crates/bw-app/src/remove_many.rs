//! `job.remove` and `job.forget` on jobs named by id, under the rule of
//! `crate::bulk`.

use bw_core::ids::{JobId, RemovalId};

use crate::bulk::{Bulk, Skip};
use crate::remove::{Prepared, Removal};
use crate::undo::Removed;
use crate::{AppError, Data, Engine};

/// What [`Engine::remove_jobs`] did.
#[derive(Debug)]
pub struct RemovedJobs {
    pub jobs: Bulk<JobId>,
    /// Brings back every removed job that can come back; `None` when none can.
    pub undo: Option<RemovalId>,
    /// How many of their files went to the Trash.
    pub trashed: usize,
}

impl Engine {
    /// Removes the jobs of `ids` as `removal` asks, a batch at a time: each
    /// is stopped and its data dealt with outside the jobs lock, then the
    /// batch leaves the list in one transaction. A job whose file cannot go
    /// to the Trash stays and is skipped as `Failed`.
    pub async fn remove_jobs(&self, ids: &[JobId], removal: Removal) -> Result<RemovedJobs, AppError> {
        let removed = Bulk::run(ids, |batch| self.remove_batch(batch, removal)).await?;
        let (mut done, mut held) = (Vec::with_capacity(removed.done.len()), Vec::new());
        for (id, one) in removed.done {
            done.push(id);
            held.extend(one);
        }
        let trashed = held.iter().filter(|one| one.trashed.is_some()).count();
        Ok(RemovedJobs {
            jobs: Bulk {
                done,
                skipped: removed.skipped,
            },
            undo: self.keep_for_undo(held),
            trashed,
        })
    }

    /// Removes the jobs of `ids` for good, then overwrites what the store
    /// kept of them once (F-7.3).
    pub async fn forget_jobs(&self, ids: &[JobId]) -> Result<Bulk<JobId>, AppError> {
        let removal = Removal {
            data: Data::KeepFinished,
            expect: None,
        };
        let removed = Bulk::run(ids, |batch| self.remove_batch(batch, removal)).await?;
        if !removed.done.is_empty() {
            self.core.shared.jobs.state.purge().await?;
        }
        Ok(Bulk {
            done: removed.done.into_iter().map(|(id, _)| id).collect(),
            skipped: removed.skipped,
        })
    }

    async fn remove_batch(
        &self,
        batch: &[JobId],
        removal: Removal,
    ) -> Result<Bulk<(JobId, Option<Removed>)>, AppError> {
        let mut prepared: Bulk<Prepared> = Bulk::default();
        for (index, id) in batch.iter().enumerate() {
            match self.prepare(*id, removal).await {
                Ok(Ok(one)) => prepared.done.push(one),
                Ok(Err(skip)) => prepared.skip(*id, skip),
                Err(AppError::Storage(_)) => prepared.skip(*id, Skip::Failed),
                // What was prepared, files trashed among it, still leaves
                // the list; the store failing again fails the batch.
                Err(_) => {
                    let rest = &batch[index..];
                    rest.iter().for_each(|id| prepared.skip(*id, Skip::Failed));
                    break;
                }
            }
        }
        self.commit_removals(prepared).await
    }
}
