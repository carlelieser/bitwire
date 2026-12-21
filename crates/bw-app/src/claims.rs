//! File names that jobs hold in their folders, finished or not.

use std::collections::HashSet;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::{TargetPath, numbered};
use bw_core::ports::JobRecord;

use crate::{AppError, Engine};

/// The refusal for a name that is already in the folder.
pub(crate) fn taken(target: &TargetPath) -> AppError {
    let name = target.as_path().file_name().unwrap_or_default();
    AppError::InvalidInput(format!(
        "a file named {} already exists in this folder",
        name.to_string_lossy()
    ))
}

impl Engine {
    /// Refuses `target` when a job other than `id` has it as its own.
    pub(crate) async fn refuse_claimed(&self, id: JobId, target: &TargetPath) -> Result<(), AppError> {
        if self.claimed_targets(Some(id)).await?.contains(target) {
            return Err(taken(target));
        }
        Ok(())
    }

    /// Gives each record the first name, from its own and then `name (1).ext`
    /// on, that no file or other job holds in its folder.
    pub(crate) async fn number_taken(&self, records: &mut [JobRecord]) -> Result<(), AppError> {
        let mut claimed = self.claimed_targets(None).await?;
        for record in records {
            let free = self.first_free(record, &claimed).await?;
            if let Some(name) = free.as_path().file_name() {
                record.name = name.to_string_lossy().into_owned();
            }
            claimed.insert(free);
        }
        Ok(())
    }

    async fn first_free(
        &self,
        record: &JobRecord,
        claimed: &HashSet<TargetPath>,
    ) -> Result<TargetPath, AppError> {
        let wanted = self.core.shared.target(record, &record.name)?;
        let mut candidate = wanted.clone();
        let mut attempt = 0;
        while self.is_taken(&candidate, claimed).await? {
            attempt += 1;
            candidate = TargetPath::new(numbered(wanted.as_path(), attempt))
                .map_err(|error| AppError::InvalidInput(error.to_string()))?;
        }
        Ok(candidate)
    }

    async fn is_taken(&self, target: &TargetPath, claimed: &HashSet<TargetPath>) -> Result<bool, AppError> {
        if claimed.contains(target) {
            return Ok(true);
        }
        self.core
            .shared
            .storage
            .exists(target)
            .await
            .map_err(AppError::Storage)
    }

    /// The targets of every job that holds its name, except job `except`.
    async fn claimed_targets(&self, except: Option<JobId>) -> Result<HashSet<TargetPath>, AppError> {
        let mut targets = HashSet::new();
        for job in self.jobs().await? {
            if Some(job.id) != except && holds_name(&job) {
                targets.insert(self.claimed_target(&job).await?);
            }
        }
        Ok(targets)
    }

    /// Where `job`'s file is or will be: its stored name, else its job name.
    async fn claimed_target(&self, job: &JobRecord) -> Result<TargetPath, AppError> {
        let shared = &self.core.shared;
        let resources = shared.jobs.state.resources(job.id).await?;
        let name = resources.first().map_or(&job.name, |resource| &resource.name);
        shared.target(job, name)
    }
}

/// A finished job's file is on disk, which the storage check covers, or gone.
fn holds_name(job: &JobRecord) -> bool {
    job.state != State::Complete
}
