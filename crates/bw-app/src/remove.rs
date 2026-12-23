//! `job.remove`: taking a job off the list, and what happens to its data.

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::TargetPath;
use bw_core::ports::{
    DomainEvent, JobRecord, Preallocate, ResourceRecord, StateWrite, StorageErrorKind, Trashed,
};

use crate::actor::Stop;
use crate::bulk::{Bulk, Skip};
use crate::undo::Removed;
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

/// The state group a client confirmed a job in (`job.remove`'s `expect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Complete.
    Finished,
    /// In any other state.
    Unfinished,
}

impl Group {
    pub fn of(state: State) -> Self {
        if state == State::Complete {
            Self::Finished
        } else {
            Self::Unfinished
        }
    }
}

/// How to remove jobs: what happens to their data, and the group the
/// client confirmed each was in, when it says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Removal {
    pub data: Data,
    pub expect: Option<Group>,
}

/// A job ready to leave the list: stopped, its file in the Trash or its
/// part deleted as asked, and what Undo needs, unless that removal is final.
pub(crate) struct Prepared {
    /// As it was once stopped; a job in another state by the commit stays.
    pub job: JobRecord,
    pub removed: Option<Removed>,
}

impl Engine {
    /// Removes the job. When its file cannot go to the Trash, the job stays.
    /// Returns what [`Engine::keep_for_undo`] needs to bring it back, unless
    /// its unfinished part was deleted, which makes the removal final.
    pub async fn remove(&self, id: JobId, data: Data) -> Result<Option<Removed>, AppError> {
        let removal = Removal { data, expect: None };
        let prepared = self
            .prepare(id, removal)
            .await?
            .map_err(|_| AppError::UnknownJob(id))?;
        let state = prepared.job.state;
        let one = Bulk {
            done: vec![prepared],
            skipped: Vec::new(),
        };
        let mut committed = self.commit_removals(one).await?;
        match committed.done.pop() {
            Some((_, removed)) => Ok(removed),
            None if committed.skipped.iter().any(|skip| skip.reason == Skip::Gone) => {
                Err(AppError::UnknownJob(id))
            }
            None => Err(AppError::NotAllowed {
                job: id,
                state,
                command: "job.remove",
            }),
        }
    }

    /// Stops the job and deals with its data as `removal` asks, outside
    /// the jobs lock; the job is skipped when it is gone or no longer in
    /// the group the client confirmed. A file that cannot go to the
    /// Trash fails it with the storage error.
    pub(crate) async fn prepare(
        &self,
        id: JobId,
        removal: Removal,
    ) -> Result<Result<Prepared, Skip>, AppError> {
        let is_kept = |job: &JobRecord| removal.expect.is_none_or(|group| group == Group::of(job.state));
        let Some(job) = self.core.shared.jobs.state.job(id).await? else {
            return Ok(Err(Skip::Gone));
        };
        if !is_kept(&job) {
            return Ok(Err(Skip::StateChanged));
        }
        let data = removal.data;
        let stop = if data == Data::Keep {
            Stop::Pause
        } else {
            Stop::Remove
        };
        self.core.halt(id, stop).await;
        // Read once stopped: a job that just finished has a file, not a part.
        let Some(job) = self.core.shared.jobs.state.job(id).await? else {
            return Ok(Err(Skip::Gone));
        };
        if !is_kept(&job) {
            return Ok(Err(Skip::StateChanged));
        }
        let removed = if job.state == State::Complete || data == Data::Keep {
            Some(self.removed(job.clone(), data).await?)
        } else {
            // A transfer deletes the part it has open; a job that was waiting
            // to retry had closed its own.
            self.discard_part(&job).await?;
            None
        };
        Ok(Ok(Prepared { job, removed }))
    }

    /// Deletes the prepared jobs in one batch under the jobs lock, each
    /// still in the state it was prepared in; the others are skipped.
    pub(crate) async fn commit_removals(
        &self,
        prepared: Bulk<Prepared>,
    ) -> Result<Bulk<(JobId, Option<Removed>)>, AppError> {
        let jobs = &self.core.shared.jobs;
        let held = jobs.hold().await;
        let mut committed = Bulk {
            done: Vec::with_capacity(prepared.done.len()),
            skipped: prepared.skipped,
        };
        for one in prepared.done {
            let id = one.job.id;
            match jobs.state.job(id).await? {
                None => committed.skip(id, Skip::Gone),
                Some(now) if now.state != one.job.state => committed.skip(id, Skip::StateChanged),
                Some(_) => committed.done.push((id, one.removed)),
            }
        }
        let deletes = committed.done.iter().map(|(id, _)| StateWrite::DeleteJob(*id));
        held.commit(deletes.collect()).await?;
        drop(held);
        for (job, _) in &committed.done {
            jobs.events.publish(DomainEvent::JobRemoved { job: *job });
        }
        self.core.kick();
        Ok(committed)
    }

    /// What brings the job back, once its finished file is in the Trash
    /// when `data` asks for that.
    async fn removed(&self, job: JobRecord, data: Data) -> Result<Removed, AppError> {
        let shared = &self.core.shared;
        let resources = shared.jobs.state.resources(job.id).await?;
        let stored = self.stored_writes(job.id, &resources).await?;
        let log = shared.jobs.state.job_log(job.id, None).await?.entries;
        let is_complete = job.state == State::Complete;
        let target = if is_complete {
            shared.target(&job, &job.name)?
        } else {
            shared.claimed_target(&job).await?
        };
        let trashed = if is_complete && data == Data::Delete && !job.is_file_replaced {
            self.trash_file(&target).await?
        } else {
            None
        };
        Ok(Removed {
            job,
            resources,
            stored,
            log,
            target,
            trashed,
        })
    }

    /// The writes that put back what the job keeps beside its row: segment
    /// maps, request context, and last response.
    async fn stored_writes(
        &self,
        job: JobId,
        resources: &[ResourceRecord],
    ) -> Result<Vec<StateWrite>, AppError> {
        let state = &self.core.shared.jobs.state;
        let mut stored = Vec::new();
        for resource in resources {
            if let Some(map) = state.segment_map(resource.id).await? {
                stored.push(StateWrite::PutSegmentMap {
                    resource: resource.id,
                    map,
                });
            }
        }
        if let Some(sealed) = state.request_context(job).await? {
            stored.push(StateWrite::PutRequestContext { job, sealed });
        }
        if let Some(response) = state.last_response(job).await? {
            stored.push(StateWrite::PutLastResponse { job, response });
        }
        Ok(stored)
    }

    /// A file someone already moved or deleted needs nothing more.
    async fn trash_file(&self, file: &TargetPath) -> Result<Option<Trashed>, AppError> {
        match self.core.shared.storage.trash(file).await {
            Ok(trashed) => Ok(Some(trashed)),
            Err(error) if error.kind == StorageErrorKind::NotFound => Ok(None),
            Err(error) => Err(AppError::Storage(error)),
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
