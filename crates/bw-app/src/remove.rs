//! `job.remove`: taking a job off the list, and what happens to its data.

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{DomainEvent, JobRecord, Preallocate, StateWrite, StorageErrorKind};

use crate::actor::Stop;
use crate::{AppError, Engine};

/// What removing a job does with what it downloaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Data {
    /// Deletes an unfinished part, which nothing else can open, and leaves a
    /// finished file.
    #[default]
    KeepFinished,
    /// Leaves an unfinished part too.
    Keep,
    /// Deletes an unfinished part and moves a finished file to the Trash.
    Delete,
}

impl Engine {
    /// Removes the job. When its file cannot go to the Trash, the job stays.
    pub async fn remove(&self, id: JobId, data: Data) -> Result<(), AppError> {
        self.job(id).await?;
        let stop = if data == Data::Keep {
            Stop::Pause
        } else {
            Stop::Remove
        };
        self.core.halt(id, stop).await;
        // Read once stopped: a job that just finished has a file, not a part.
        let job = self.job(id).await?;
        match (job.state == State::Complete, data) {
            (true, Data::Delete) => self.trash_file(&job).await?,
            // A transfer deletes the part it has open; a job that was waiting
            // to retry had closed its own.
            (false, Data::Delete | Data::KeepFinished) => self.discard_part(&job).await?,
            _ => {}
        }
        let jobs = &self.core.shared.jobs;
        jobs.commit(vec![StateWrite::DeleteJob(id)]).await?;
        jobs.events.publish(DomainEvent::JobRemoved { job: id });
        self.core.kick();
        Ok(())
    }

    /// A file someone already moved or deleted needs nothing more.
    async fn trash_file(&self, job: &JobRecord) -> Result<(), AppError> {
        let shared = &self.core.shared;
        match shared.storage.trash(&shared.target(job, &job.name)?).await {
            Err(error) if error.kind != StorageErrorKind::NotFound => Err(AppError::Storage(error)),
            _ => Ok(()),
        }
    }

    async fn discard_part(&self, job: &JobRecord) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let Some(resource) = shared.jobs.state.resources(job.id).await?.into_iter().next() else {
            return Ok(());
        };
        let target = shared.target(job, &resource.name)?;
        let failed = AppError::Storage;
        let part = shared
            .storage
            .prepare(&target, None, Preallocate::Auto)
            .await
            .map_err(failed)?;
        shared.storage.discard(part).await.map_err(failed)
    }
}
