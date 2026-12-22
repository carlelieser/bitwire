//! Moving a job's file to its new name or folder (`job.update`).

use std::path::{Path, PathBuf};

use bw_core::ids::JobId;
use bw_core::job::{Event, PauseReason, ResumeScope};
use bw_core::path::TargetPath;
use bw_core::ports::{DomainEvent, JobRecord, ResourceRecord, StateWrite, StorageErrorKind, StoragePort};
use bw_core::scheduler::holds_slot;

use super::COMMAND;
use crate::actor::Stop;
use crate::{AppError, Engine, claims, fresh};

/// Where the job's file is now and where it goes.
struct Move {
    from: TargetPath,
    to: TargetPath,
    name: Option<String>,
    directory: Option<PathBuf>,
}

impl Engine {
    pub(super) async fn relocate(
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
        let edit = |job: &mut JobRecord| {
            if let Some(name) = &name {
                job.name.clone_from(name);
            }
            if let Some(directory) = &directory {
                job.directory = Some(directory.clone());
            }
        };
        shared.jobs.update_many(&[id], edit, extra).await?;
        shared.jobs.events.publish(DomainEvent::JobUpdated { job: id });
        Ok(())
    }
}

/// Refuses a folder the job's file could not go in: the folder itself, or,
/// as `relocate` creates a missing one, the nearest folder above it.
pub(super) async fn writable(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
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
