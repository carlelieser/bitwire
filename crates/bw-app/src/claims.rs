//! File names that jobs hold in their folders, finished or not.

use std::collections::HashSet;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::{ConflictPolicy, TargetPath, numbered};
use bw_core::ports::JobRecord;

use crate::engine::Shared;
use crate::{AppError, Engine};

/// The refusal for a name that is already in the folder.
pub(crate) fn taken(target: &TargetPath) -> AppError {
    let name = target.as_path().file_name().unwrap_or_default();
    AppError::NameTaken(name.to_string_lossy().into_owned())
}

impl Engine {
    /// Refuses `target` when a job other than `id` has it as its own.
    pub(crate) async fn refuse_claimed(&self, id: JobId, target: &TargetPath) -> Result<(), AppError> {
        if self.core.shared.claimed_targets(Some(id)).await?.contains(target) {
            return Err(taken(target));
        }
        Ok(())
    }

    /// Gives each record the first name, from its own and then `name (1).ext`
    /// on, that no other job holds in its folder, nor a file under `Rename`.
    pub(crate) async fn number_taken(&self, records: &mut [JobRecord]) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let mut claimed = shared.claimed_targets(None).await?;
        for record in records {
            let wanted = shared.target(record, &record.name)?;
            let free = shared
                .first_free(wanted, &claimed, record.conflict.policy)
                .await?;
            if let Some(name) = free.as_path().file_name() {
                record.name = name.to_string_lossy().into_owned();
            }
            claimed.insert(free);
        }
        Ok(())
    }
}

impl Shared {
    /// The first of `name`, `name (1).ext`, ... that no job other than
    /// `job` holds in `job`'s folder, nor a file under `Rename`.
    pub(crate) async fn free_target(&self, job: &JobRecord, name: &str) -> Result<TargetPath, AppError> {
        let claimed = self.claimed_targets(Some(job.id)).await?;
        self.first_free(self.target(job, name)?, &claimed, job.conflict.policy)
            .await
    }

    /// The policy decides only whether a file at `wanted` itself counts: a
    /// numbered name never replaces or stops at a file, under any policy.
    async fn first_free(
        &self,
        wanted: TargetPath,
        claimed: &HashSet<TargetPath>,
        policy: ConflictPolicy,
    ) -> Result<TargetPath, AppError> {
        let mut candidate = wanted.clone();
        let mut attempt = 0;
        let mut is_file_ignored = policy != ConflictPolicy::Rename;
        while self.is_taken(&candidate, claimed, is_file_ignored).await? {
            is_file_ignored = false;
            attempt += 1;
            candidate = TargetPath::new(numbered(wanted.as_path(), attempt)).map_err(AppError::from)?;
        }
        Ok(candidate)
    }

    /// Whether another job holds `target`, or, unless `is_file_ignored`, a
    /// file has it.
    async fn is_taken(
        &self,
        target: &TargetPath,
        claimed: &HashSet<TargetPath>,
        is_file_ignored: bool,
    ) -> Result<bool, AppError> {
        if claimed.contains(target) {
            return Ok(true);
        }
        if is_file_ignored {
            return Ok(false);
        }
        self.storage.exists(target).await.map_err(AppError::Storage)
    }

    /// The targets of every job that holds its name, except job `except`,
    /// and of removed jobs while Undo can bring them back.
    async fn claimed_targets(&self, except: Option<JobId>) -> Result<HashSet<TargetPath>, AppError> {
        let mut targets: HashSet<TargetPath> = self
            .removals
            .held_targets(self.jobs.clock.now())
            .into_iter()
            .collect();
        for job in self.jobs.state.jobs(None).await? {
            if Some(job.id) != except && holds_name(&job) {
                targets.insert(self.claimed_target(&job).await?);
            }
        }
        Ok(targets)
    }

    /// Where `job`'s file is or will be: its stored name, else its job name.
    pub(crate) async fn claimed_target(&self, job: &JobRecord) -> Result<TargetPath, AppError> {
        let resources = self.jobs.state.resources(job.id).await?;
        let name = resources.first().map_or(&job.name, |resource| &resource.name);
        self.target(job, name)
    }
}

/// A finished job's file is on disk, which the storage check covers, or gone.
fn holds_name(job: &JobRecord) -> bool {
    job.state != State::Complete
}
