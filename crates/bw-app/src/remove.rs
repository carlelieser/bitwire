//! `job.remove`: taking a job off the list, and what happens to its data.

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::TargetPath;
use bw_core::ports::{
    DomainEvent, HistoryEntry, JobRecord, Preallocate, ResourceRecord, StateWrite, StorageErrorKind, Trashed,
};

use crate::actor::Stop;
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

impl Engine {
    /// Removes the job. When its file cannot go to the Trash, the job stays.
    /// Returns what [`Engine::keep_for_undo`] needs to bring it back, unless
    /// its unfinished part was deleted, which makes the removal final.
    pub async fn remove(&self, id: JobId, data: Data) -> Result<Option<Removed>, AppError> {
        self.job(id).await?;
        let stop = if data == Data::Keep {
            Stop::Pause
        } else {
            Stop::Remove
        };
        self.core.halt(id, stop).await;
        let jobs = &self.core.shared.jobs;
        // Read once stopped, as a job that just finished has a file, not a
        // part; and under the jobs lock through the delete, so the
        // retention pass cannot remove it in between.
        let held = jobs.hold().await;
        let job = jobs.get(id).await?;
        let is_part_kept = data == Data::Keep;
        let removed = if job.state == State::Complete || is_part_kept {
            Some(self.removed(job, data).await?)
        } else {
            // A transfer deletes the part it has open; a job that was waiting
            // to retry had closed its own.
            self.discard_part(&job).await?;
            None
        };
        held.commit(vec![StateWrite::DeleteJob(id)]).await?;
        drop(held);
        self.announce_removal(id);
        Ok(removed)
    }

    /// Removes a job the retention pass listed, as a person's removal from
    /// the history does, but keeps nothing for undo: only while it is still
    /// the completion the pass listed, checked under the jobs lock through
    /// the delete. A job that is gone, has started again, or came back by
    /// Undo, which gives it a new place in the order, stays as it is.
    pub(crate) async fn expire(&self, listed: HistoryEntry) -> Result<(), AppError> {
        let jobs = &self.core.shared.jobs;
        let held = jobs.hold().await;
        let stored = jobs.state.job(listed.job).await?;
        let is_listed_completion = stored.is_some_and(|job| {
            let is_complete = job.state == State::Complete;
            let is_same = (job.completion, job.ages_from) == (Some(listed.completion), listed.ages_from);
            is_complete && is_same
        });
        if !is_listed_completion {
            return Ok(());
        }
        held.commit(vec![StateWrite::DeleteJob(listed.job)]).await?;
        drop(held);
        self.announce_removal(listed.job);
        Ok(())
    }

    fn announce_removal(&self, id: JobId) {
        self.core
            .shared
            .jobs
            .events
            .publish(DomainEvent::JobRemoved { job: id });
        self.core.kick();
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
    /// maps, request context, last response, and a torrent job's torrent
    /// and progress.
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
        if let Some(torrent) = state.torrent(job).await? {
            stored.push(StateWrite::PutTorrent {
                job,
                torrent: Box::new(torrent),
            });
        }
        if let Some(progress) = state.torrent_progress(job).await? {
            stored.push(StateWrite::PutTorrentProgress {
                job,
                progress: Box::new(progress),
            });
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
