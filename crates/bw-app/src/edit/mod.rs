//! `job.update` (FEATURES, Job editor): renaming a job, moving it to
//! another folder or queue, and changing its checksum, request options,
//! connection limit, and conflict policy. An active job is paused while its
//! partial file moves, then resumed.

mod relocate;

use std::path::PathBuf;

use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::filename::sanitize;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{DomainEvent, JobRecord};
use bw_core::request_rules::{RequestField, RequestRefusal};

use crate::engine::absolute;
use crate::jobs::Placement;
use crate::request::{RequestChange, check_connections};
use crate::{AppError, Engine};

const COMMAND: &str = "job.update";

/// What `Engine::update_job` changes; `None` keeps a field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobChange {
    /// The file's name in its folder.
    pub name: Option<String>,
    /// Absolute folder.
    pub directory: Option<PathBuf>,
    pub queue: Option<QueueId>,
    /// The user's checksum; `Some(None)` removes it.
    pub checksum: Option<Option<Checksum>>,
    /// Headers, cookies, user agent, and referrer.
    pub request: RequestChange,
    /// The job's own connection limit; `Some(None)` uses `connections.per_job`.
    pub max_connections: Option<Option<u16>>,
    /// What the job does when a file already has its name.
    pub conflict: Option<ConflictPolicy>,
}

/// The stored options `job.update` changes besides the job's place.
struct Options {
    request: RequestChange,
    max_connections: Option<Option<u16>>,
    conflict: Option<ConflictPolicy>,
}

impl Engine {
    /// Changes a job that has not finished. When its file cannot move, the
    /// job stays in its old folder, paused.
    pub async fn update_job(&self, id: JobId, change: JobChange) -> Result<JobRecord, AppError> {
        let job = self.job(id).await?;
        if job.state == State::Complete {
            return Err(AppError::NotAllowed {
                job: id,
                state: job.state,
                command: COMMAND,
            });
        }
        self.check_place(&job, &change).await?;
        let name = change.name.as_deref().map(valid_name).transpose()?;
        if change.conflict == Some(ConflictPolicy::Overwrite) && name.is_none() {
            self.refuse_unnamed(&job).await?;
        }
        change.request.check().map_err(AppError::RequestOption)?;
        check_connections(change.max_connections.flatten()).map_err(AppError::RequestOption)?;
        let options = Options {
            request: change.request,
            max_connections: change.max_connections,
            conflict: change.conflict,
        };
        self.set_options(id, options).await?;
        if name.is_some() || change.directory.is_some() {
            self.relocate(&job, name, change.directory).await?;
        }
        if let Some(queue) = change.queue.filter(|queue| *queue != job.queue) {
            self.move_jobs(&[id], queue, Placement::Bottom).await?;
        }
        if let Some(checksum) = change.checksum {
            self.set_checksum(id, checksum).await?;
        }
        self.job(id).await
    }

    /// Refuses a queue that does not exist and a folder the job's file
    /// could not go in, before anything changes.
    async fn check_place(&self, job: &JobRecord, change: &JobChange) -> Result<(), AppError> {
        if let Some(queue) = change.queue {
            self.queue(queue).await?;
        }
        if let Some(directory) = &change.directory {
            absolute(directory)?;
            if job.directory.as_ref() != Some(directory) {
                relocate::writable(self.core.shared.storage.as_ref(), directory).await?;
            }
        }
        Ok(())
    }

    /// Stores changed request options, connection limit, and conflict
    /// policy together, with the context's next revision. A running attempt
    /// keeps the request options and limit it started with; the next one
    /// uses them. The policy applies from its next check of the name.
    async fn set_options(&self, id: JobId, options: Options) -> Result<(), AppError> {
        let Options {
            request,
            max_connections,
            conflict,
        } = options;
        let is_unchanged = max_connections.is_none() && conflict.is_none();
        if request.is_empty() && is_unchanged {
            return Ok(());
        }
        let _editing = self.core.shared.contexts.editing.lock().await;
        let mut writes = Vec::new();
        let mut revision = None;
        if !request.is_empty() {
            let (next, write) = self.changed_context(&self.job(id).await?, request).await?;
            revision = Some(next);
            writes.push(write);
        }
        let jobs = &self.core.shared.jobs;
        let change = |job: &mut JobRecord| {
            if let Some(count) = max_connections {
                job.max_connections = count;
            }
            if let Some(policy) = conflict {
                job.conflict = policy.into();
            }
            if let Some(next) = revision {
                job.context_revision = next;
            }
        };
        jobs.update(id, change, writes).await?;
        jobs.events.publish(DomainEvent::JobUpdated { job: id });
        Ok(())
    }

    /// Refuses `overwrite` for a job whose name the server may still
    /// change: the job editor shows the name a file is replaced under.
    async fn refuse_unnamed(&self, job: &JobRecord) -> Result<(), AppError> {
        let resources = self.core.shared.jobs.state.resources(job.id).await?;
        if resources.is_empty() {
            let reason = "overwrite needs the file's name, so the file it replaces is known";
            let refusal = RequestRefusal::new(RequestField::Conflict, reason);
            return Err(AppError::RequestOption(refusal));
        }
        Ok(())
    }

    /// Replaces the user's checksum. A verifying job is judged against the
    /// checksums it has once hashing ends, so this waits while a verdict
    /// is being stored.
    async fn set_checksum(&self, id: JobId, checksum: Option<Checksum>) -> Result<(), AppError> {
        let _placing = self.core.shared.placing.lock().await;
        let jobs = &self.core.shared.jobs;
        let replace = |job: &mut JobRecord| {
            job.checksums.retain(|kept| kept.origin != ChecksumOrigin::User);
            job.checksums.splice(0..0, checksum);
        };
        jobs.update(id, replace, Vec::new()).await?;
        jobs.events.publish(DomainEvent::JobUpdated { job: id });
        Ok(())
    }
}

/// A name that is a file name as given, apart from surrounding spaces.
pub(crate) fn valid_name(text: &str) -> Result<String, AppError> {
    let trimmed = text.trim();
    let cleaned = sanitize(trimmed);
    if trimmed.is_empty() || cleaned != trimmed {
        return Err(AppError::InvalidInput(format!("{text:?} is not a file name")));
    }
    Ok(cleaned)
}
