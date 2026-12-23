//! `job.remove`: taking a job off the list, and what happens to its data.

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::TargetPath;
use bw_core::ports::{
    DomainEvent, JobRecord, Preallocate, ResourceRecord, StateWrite, StorageErrorKind, Trashed,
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
        // Read once stopped: a job that just finished has a file, not a part.
        let job = self.job(id).await?;
        let is_part_kept = data == Data::Keep;
        let removed = if job.state == State::Complete || is_part_kept {
            if job.state == State::Complete {
                // A finished torrent's store goes with the job, which
                // seeds from it no more.
                crate::torrent::discard_store(&self.core.shared, &job).await?;
            }
            Some(self.removed(job, data).await?)
        } else {
            // A transfer deletes the part it has open; a job that was waiting
            // to retry had closed its own.
            self.discard_part(&job).await?;
            None
        };
        let jobs = &self.core.shared.jobs;
        jobs.commit(vec![StateWrite::DeleteJob(id)]).await?;
        jobs.events.publish(DomainEvent::JobRemoved { job: id });
        self.core.kick();
        Ok(removed)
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
        let is_trashed = is_complete && data == Data::Delete && !job.is_file_replaced;
        let torrent_files = crate::torrent::finished_files(shared, &job).await?;
        let (trashed, files) = match torrent_files {
            Some(files) if is_trashed => (None, self.trash_files(files).await?),
            None if is_trashed => (self.trash_file(&target).await?, Vec::new()),
            _ => (None, Vec::new()),
        };
        Ok(Removed {
            job,
            resources,
            stored,
            log,
            target,
            trashed,
            files,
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

    /// Moves each of a torrent's files to the Trash, keeping how each can
    /// come back; one already gone needs nothing.
    async fn trash_files(&self, files: Vec<TargetPath>) -> Result<Vec<(TargetPath, Trashed)>, AppError> {
        let mut trashed = Vec::with_capacity(files.len());
        for file in files {
            if let Some(went) = self.trash_file(&file).await? {
                trashed.push((file, went));
            }
        }
        Ok(trashed)
    }

    async fn discard_part(&self, job: &JobRecord) -> Result<(), AppError> {
        let shared = &self.core.shared;
        crate::torrent::discard_stored(shared, job).await?;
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
