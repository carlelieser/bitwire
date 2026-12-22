//! Moving a job's file to another name or folder for `job.update`.

use bw_core::ids::{JobId, ResourceId};
use bw_core::job::{Event, PauseReason, ResumeScope};
use bw_core::path::TargetPath;
use bw_core::ports::{JobRecord, ResourceRecord, StateWrite};
use bw_core::scheduler::holds_slot;

use super::{COMMAND, JobChange};
use crate::actor::Stop;
use crate::{AppError, Engine, claims, fresh};

/// Where the job's file is now and where it goes.
pub(super) struct Move {
    from: TargetPath,
    to: TargetPath,
    resource: Option<ResourceRecord>,
}

impl Move {
    /// Whether there is a part on disk to move.
    fn is_moving_part(&self) -> bool {
        self.resource.is_some() && self.from != self.to
    }
}

impl Engine {
    /// Where `change` takes `job`'s file; refused when a finished file or
    /// another job holds that name, before the job is touched.
    pub(super) async fn planned_move(&self, job: &JobRecord, change: &JobChange) -> Result<Move, AppError> {
        let shared = &self.core.shared;
        let resource = shared.jobs.state.resources(job.id).await?.into_iter().next();
        let current = resource.as_ref().map_or(&job.name, |resource| &resource.name);
        let destination = JobRecord {
            directory: change.directory.clone().or_else(|| job.directory.clone()),
            ..job.clone()
        };
        let planned = Move {
            from: shared.target(job, current)?,
            to: shared.target(&destination, change.name.as_deref().unwrap_or(current))?,
            resource,
        };
        self.refuse_taken(job.id, &planned).await?;
        Ok(planned)
    }

    /// Moves the file and stores `change`, pausing an active job
    /// meanwhile. The naming lock is held from the last check of the
    /// target to the stored name, so no job picks it between; it is taken
    /// only once the job is stopped, so a transfer waiting for it is never
    /// awaited here.
    pub(super) async fn relocate(
        &self,
        job: &JobRecord,
        change: &JobChange,
        planned: Move,
    ) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let is_active = holds_slot(job.state);
        if is_active {
            let pause = Event::Pause(PauseReason::User);
            shared.jobs.apply(job.id, pause, COMMAND).await?;
            self.core.halt(job.id, Stop::Pause).await;
        }
        {
            let _naming = shared.naming.lock().await;
            self.refuse_taken(job.id, &planned).await?;
            self.store(job, change, Some(&planned)).await?;
        }
        if is_active {
            let resume = Event::Resume(ResumeScope::Job);
            shared.jobs.apply(job.id, resume, COMMAND).await?;
            self.core.kick();
        }
        Ok(())
    }

    /// Refuses a move onto a name a finished file or another job holds.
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

    /// Moves the part to its new place; returns the write that stores its
    /// new `name`, if it has one.
    pub(super) async fn move_part(
        &self,
        id: JobId,
        planned: &Move,
        name: Option<&String>,
    ) -> Result<Option<StateWrite>, AppError> {
        let shared = &self.core.shared;
        if planned.is_moving_part() {
            let moved = shared.storage.relocate(&planned.from, &planned.to).await;
            moved.map_err(AppError::Storage)?;
        }
        let fresh = || ResourceRecord {
            id: fresh::id(&*shared.jobs.clock, ResourceId::from_parts),
            job: id,
            name: String::new(),
            size: None,
            validator: None,
        };
        let named = name.map(|name| ResourceRecord {
            name: name.clone(),
            ..planned.resource.clone().unwrap_or_else(fresh)
        });
        Ok(named.map(StateWrite::PutResource))
    }

    /// Puts the part back where [`Engine::move_part`] took it from.
    pub(super) async fn move_back(&self, planned: &Move) -> Result<(), AppError> {
        if !planned.is_moving_part() {
            return Ok(());
        }
        let storage = &self.core.shared.storage;
        storage
            .relocate(&planned.to, &planned.from)
            .await
            .map_err(AppError::Storage)
    }
}
