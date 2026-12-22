//! `job.update` (FEATURES, Job editor): renaming a job, moving it to
//! another folder or queue, and changing its checksum, request options,
//! connection limit, and download limit. An active job is paused while its
//! partial file moves, then resumed.

mod check;
mod relocate;

use std::path::PathBuf;

use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::limit_rules::{LimitField, check_limit};
use bw_core::ports::{DomainEvent, JobRecord};

use crate::engine::absolute;
use crate::jobs::Placement;
use crate::request::{RequestChange, check_connections};
use crate::{AppError, Engine};
pub(crate) use check::valid_name;
use check::writable;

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
    /// The job's own download limit in bytes per second; `Some(None)`
    /// removes it.
    pub download_limit: Option<Option<u64>>,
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
        if let Some(queue) = change.queue {
            self.queue(queue).await?;
        }
        if let Some(directory) = &change.directory {
            absolute(directory)?;
            if job.directory.as_ref() != Some(directory) {
                writable(self.core.shared.storage.as_ref(), directory).await?;
            }
        }
        let name = change.name.as_deref().map(valid_name).transpose()?;
        change.request.check().map_err(AppError::RequestOption)?;
        check_connections(change.max_connections.flatten()).map_err(AppError::RequestOption)?;
        check_limit(change.download_limit.flatten(), LimitField::DownloadLimit)?;
        self.set_options(id, &change).await?;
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

    /// Stores changed request options, connection limit, and download
    /// limit together, with the context's next revision. A running attempt
    /// keeps the options and connection limit it started with, and the next
    /// one uses them; the download limit applies to it at once.
    async fn set_options(&self, id: JobId, change: &JobChange) -> Result<(), AppError> {
        let JobChange {
            request,
            max_connections,
            download_limit,
            ..
        } = change.clone();
        let is_limits_kept = max_connections.is_none() && download_limit.is_none();
        if request.is_empty() && is_limits_kept {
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
            if let Some(limit) = download_limit {
                job.download_limit = limit;
            }
            if let Some(next) = revision {
                job.context_revision = next;
            }
        };
        jobs.update(id, change, writes).await?;
        jobs.events.publish(DomainEvent::JobUpdated { job: id });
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
