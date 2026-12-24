//! One batch of a command on jobs named by id (`crate::bulk`).

use std::collections::HashMap;

use bw_core::ids::JobId;
use bw_core::ports::JobRecord;

use super::{Change, Jobs};
use crate::AppError;
use crate::bulk::Bulk;

impl Jobs {
    /// Applies each change to its job under one hold of the lock, read in
    /// one store read, and stores them in one batch. A job that is gone, or whose state does
    /// not take its event, is skipped; any other failure stores nothing.
    pub async fn apply_many<F: FnOnce(&mut JobRecord)>(
        &self,
        changes: Vec<(JobId, Change<F>)>,
    ) -> Result<Bulk<JobRecord>, AppError> {
        let _guard = self.lock.lock().await;
        let now = self.reading();
        let ids: Vec<JobId> = changes.iter().map(|(id, _)| *id).collect();
        let mut found: HashMap<JobId, JobRecord> = self
            .state
            .jobs_by_ids(&ids)
            .await?
            .into_iter()
            .map(|job| (job.id, job))
            .collect();
        let mut staged = Bulk::default();
        for (id, change) in changes {
            let job = found.remove(&id).ok_or(AppError::UnknownJob(id));
            let outcome = job.and_then(|job| self.staged(job, change, now));
            if let Err(error) = staged.take(id, outcome) {
                staged.done.into_iter().for_each(super::staged::Staged::give_back);
                return Err(error);
            }
        }
        let done = self.store(staged.done, now).await?;
        Ok(Bulk {
            done,
            skipped: staged.skipped,
        })
    }
}
