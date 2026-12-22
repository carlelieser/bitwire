//! `job.update` (FEATURES, Job editor): renaming a job, moving it to
//! another folder or queue, and changing its checksum, request options,
//! and connection limit. An active job is paused while its partial file
//! moves, then resumed.

use std::path::{Path, PathBuf};

use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::filename::sanitize;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Event, PauseReason, ResumeScope, State};
use bw_core::path::TargetPath;
use bw_core::ports::{DomainEvent, JobRecord, ResourceRecord, StateWrite, StorageErrorKind, StoragePort};
use bw_core::scheduler::holds_slot;

use crate::actor::Stop;
use crate::engine::absolute;
use crate::jobs::Placement;
use crate::request::{RequestChange, check_connections};
use crate::{AppError, Engine, category, claims, fresh};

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
    /// The category the person sets; `Some(None)` takes the one the job's
    /// name and media type give.
    pub category: Option<Option<String>>,
}

/// Where the job's file is now and where it goes.
struct Move {
    from: TargetPath,
    to: TargetPath,
    name: Option<String>,
    directory: Option<PathBuf>,
}

impl Engine {
    /// Changes a job that has not finished, or only the category of one
    /// that has. When its file cannot move, the job stays in its old
    /// folder, paused.
    pub async fn update_job(&self, id: JobId, mut change: JobChange) -> Result<JobRecord, AppError> {
        let job = self.job(id).await?;
        let category = change.category.take();
        refuse_finished(&job, &change)?;
        if let Some(chosen) = category.as_ref().and_then(Option::as_deref) {
            self.check_category(chosen)?;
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
        self.set_options(id, change.request, change.max_connections)
            .await?;
        if name.is_some() || change.directory.is_some() {
            self.relocate(&job, name, change.directory).await?;
        }
        if let Some(queue) = change.queue.filter(|queue| *queue != job.queue) {
            self.move_jobs(&[id], queue, Placement::Bottom).await?;
        }
        if let Some(checksum) = change.checksum {
            self.set_checksum(id, checksum).await?;
        }
        if let Some(category) = category {
            self.set_category(id, category).await?;
        }
        self.job(id).await
    }

    /// Stores changed request options and connection limit together, with
    /// the context's next revision. A running attempt keeps what it started
    /// with; the next one uses them.
    async fn set_options(
        &self,
        id: JobId,
        request: RequestChange,
        max_connections: Option<Option<u16>>,
    ) -> Result<(), AppError> {
        if request.is_empty() && max_connections.is_none() {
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

    async fn relocate(
        &self,
        job: &JobRecord,
        name: Option<String>,
        directory: Option<PathBuf>,
    ) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let resource = shared.jobs.state.resources(job.id).await?.into_iter().next();
        let current = resource.as_ref().map_or(&job.name, |resource| &resource.name);
        let destination = JobRecord {
            directory: directory.clone().or_else(|| job.directory.clone()),
            ..job.clone()
        };
        let planned = Move {
            from: shared.target(job, current)?,
            to: shared.target(&destination, name.as_deref().unwrap_or(current))?,
            name,
            directory,
        };
        self.refuse_taken(job.id, &planned).await?;
        let is_active = holds_slot(job.state);
        if is_active {
            shared
                .jobs
                .apply(job.id, Event::Pause(PauseReason::User), COMMAND)
                .await?;
            self.core.halt(job.id, Stop::Pause).await;
        }
        self.move_checked(job.id, resource, planned).await?;
        if is_active {
            shared
                .jobs
                .apply(job.id, Event::Resume(ResumeScope::Job), COMMAND)
                .await?;
            self.core.kick();
        }
        Ok(())
    }

    /// Refuses a move onto a name a finished file or another job holds,
    /// before the job is touched.
    async fn refuse_taken(&self, id: JobId, planned: &Move) -> Result<(), AppError> {
        if planned.from == planned.to {
            return Ok(());
        }
        let storage = &self.core.shared.storage;
        if storage.exists(&planned.to).await.map_err(AppError::Storage)? {
            return Err(claims::taken(&planned.to));
        }
        self.refuse_claimed(id, &planned.to).await
    }

    /// Checks the target again and moves the file under the naming lock, so
    /// no job picks that name between the check and the stored name. Taken
    /// only once the job is stopped: a transfer waiting for it is never
    /// awaited here.
    async fn move_checked(
        &self,
        id: JobId,
        resource: Option<ResourceRecord>,
        planned: Move,
    ) -> Result<(), AppError> {
        let _naming = self.core.shared.naming.lock().await;
        self.refuse_taken(id, &planned).await?;
        self.move_file(id, resource, planned).await
    }

    /// Moves the part, then stores the job's new name and folder.
    async fn move_file(
        &self,
        id: JobId,
        resource: Option<ResourceRecord>,
        planned: Move,
    ) -> Result<(), AppError> {
        let shared = &self.core.shared;
        if resource.is_some() && planned.from != planned.to {
            shared
                .storage
                .relocate(&planned.from, &planned.to)
                .await
                .map_err(AppError::Storage)?;
        }
        let Move { name, directory, .. } = planned;
        let named = name.clone().map(|name| ResourceRecord {
            name,
            ..resource.unwrap_or_else(|| ResourceRecord {
                id: fresh::id(&*shared.jobs.clock, bw_core::ids::ResourceId::from_parts),
                job: id,
                name: String::new(),
                size: None,
                validator: None,
            })
        });
        let extra: Vec<StateWrite> = named.into_iter().map(StateWrite::PutResource).collect();
        let settings = &shared.settings;
        let edit = |job: &mut JobRecord| {
            if let Some(name) = &name {
                job.name.clone_from(name);
                let media_type = job.mime.clone();
                category::assign(job, &settings.get().categories, media_type.as_deref());
            }
            if let Some(directory) = &directory {
                job.directory = Some(directory.clone());
                job.is_folder_by_category = false;
            }
        };
        shared.jobs.update_many(&[id], edit, extra).await?;
        shared.jobs.events.publish(DomainEvent::JobUpdated { job: id });
        Ok(())
    }
}

/// Refuses a change to a finished job other than to its category.
fn refuse_finished(job: &JobRecord, change: &JobChange) -> Result<(), AppError> {
    if job.state != State::Complete || *change == JobChange::default() {
        return Ok(());
    }
    Err(AppError::NotAllowed {
        job: job.id,
        state: job.state,
        command: COMMAND,
    })
}

/// Refuses a folder the job's file could not go in: the folder itself, or,
/// as `relocate` creates a missing one, the nearest folder above it.
async fn writable(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
    let mut missing = None;
    for candidate in folder.ancestors() {
        match storage.check_folder(candidate).await {
            Err(error) if error.kind == StorageErrorKind::NotFound => {
                missing.get_or_insert(error);
            }
            checked => return checked.map_err(AppError::Storage),
        }
    }
    Err(AppError::Storage(
        missing.expect("a path's ancestors start with itself"),
    ))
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
