//! File names that jobs hold in their folders, finished or not.

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::TargetPath;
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
        let others = self.jobs().await?;
        for other in others.iter().filter(|other| other.id != id && holds_name(other)) {
            if self.claimed_target(other).await? == *target {
                return Err(taken(target));
            }
        }
        Ok(())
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
