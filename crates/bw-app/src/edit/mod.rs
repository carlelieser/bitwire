//! Every part of an edit is checked before any applies, and stored in one
//! batch, so a change that fails applies none of them.

mod check;
mod relocate;

use std::path::PathBuf;

use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite};

use crate::jobs::Edit;
use crate::request::RequestChange;
use crate::{AppError, Engine, TorrentRefusal, category};
pub(crate) use check::valid_name;
use relocate::Move;

const COMMAND: &str = "job.update";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobChange {
    pub name: Option<String>,
    pub directory: Option<PathBuf>,
    pub queue: Option<QueueId>,
    pub checksum: Option<Option<Checksum>>,
    pub request: RequestChange,
    pub max_connections: Option<Option<u16>>,
    pub download_limit: Option<Option<u64>>,
    pub conflict: Option<ConflictPolicy>,
    pub category: Option<Option<String>>,
}

impl JobChange {
    fn apply(&self, job: &mut JobRecord, revision: Option<u32>) {
        if let Some(name) = &self.name {
            job.source.name.clone_from(name);
        }
        if let Some(directory) = &self.directory {
            job.placement.directory = Some(directory.clone());
            job.placement.is_folder_by_category = false;
            job.placement.folder_kept = None;
        }
        if let Some(checksum) = &self.checksum {
            job.content
                .checksums
                .retain(|kept| kept.origin != ChecksumOrigin::User);
            job.content.checksums.splice(0..0, checksum.clone());
        }
        if let Some(count) = self.max_connections {
            job.limits.max_connections = count;
        }
        if let Some(limit) = self.download_limit {
            job.limits.download_limit = limit;
        }
        if let Some(policy) = self.conflict {
            job.placement.conflict = policy.into();
        }
        if let Some(next) = revision {
            job.source.context_revision = next;
        }
    }
}

impl Engine {
    pub async fn update_job(&self, id: JobId, mut change: JobChange) -> Result<JobRecord, AppError> {
        self.core.shared.jobs.unless_removing(id, "job.update").await?;
        let job = self.job(id).await?;
        let category = change.category.take();
        refuse_finished(&job, &change)?;
        refuse_torrent_move(&job, &change)?;
        if let Some(chosen) = category.as_ref().and_then(Option::as_deref) {
            self.check_category(chosen)?;
        }
        let name = self.check_change(&job, &change).await?;
        let queue = change.queue.filter(|queue| *queue != job.queue);
        let change = JobChange {
            name,
            queue,
            ..change
        };
        let is_moving_file = change.name.is_some() || change.directory.is_some();
        if is_moving_file {
            let planned = self.planned_move(&job, &change).await?;
            self.relocate(&job, &change, planned).await?;
        } else if change != JobChange::default() {
            self.store(&job, &change, None).await?;
        }
        if let Some(category) = category {
            self.set_category(id, category).await?;
        }
        self.job(id).await
    }

    /// Holds a verdict while the checksum changes, since a verifying job is
    /// judged against the checksums it has once hashing ends.
    async fn store(&self, job: &JobRecord, change: &JobChange, file: Option<&Move>) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let _editing = shared.contexts.editing.lock().await;
        let _placing = match change.checksum {
            Some(_) => Some(shared.placing.lock().await),
            None => None,
        };
        let (revision, mut extra) = self.context_write(job.id, &change.request).await?;
        if let Some(planned) = file {
            extra.extend(self.move_part(job.id, planned, change.name.as_ref()).await?);
        }
        let settings = &shared.settings;
        let edit = |record: &mut JobRecord| {
            change.apply(record, revision);
            if change.name.is_some() {
                let media_type = record.content.mime.clone();
                category::assign(record, &settings.get().categories, media_type.as_deref());
            }
        };
        let queue = change.queue;
        let stored = shared.jobs.edit(job.id, Edit { edit, extra, queue }).await;
        if let (Err(_), Some(planned)) = (&stored, file) {
            self.move_back(planned).await?;
        }
        for changed in stored? {
            let (job, has_moved) = (changed.job.id, changed.has_moved);
            shared
                .jobs
                .events
                .publish(DomainEvent::JobUpdated { job, has_moved });
        }
        if queue.is_some() {
            self.core.kick();
        }
        Ok(())
    }

    async fn context_write(
        &self,
        id: JobId,
        request: &RequestChange,
    ) -> Result<(Option<u32>, Vec<StateWrite>), AppError> {
        if request.is_empty() {
            return Ok((None, Vec::new()));
        }
        let job = self.job(id).await?;
        let (next, write) = self.changed_context(&job, request.clone()).await?;
        Ok((Some(next), vec![write]))
    }
}

/// Refused until a torrent move is built.
fn refuse_torrent_move(job: &JobRecord, change: &JobChange) -> Result<(), AppError> {
    let is_moving = change.name.is_some() || change.directory.is_some();
    if is_moving && matches!(job.source.input, Locator::Magnet(_)) {
        return Err(AppError::Torrent(TorrentRefusal::PlaceFixed));
    }
    Ok(())
}

fn refuse_finished(job: &JobRecord, change: &JobChange) -> Result<(), AppError> {
    if job.status.state != State::Complete || *change == JobChange::default() {
        return Ok(());
    }
    Err(AppError::NotAllowed {
        job: job.id,
        state: job.status.state,
        command: COMMAND,
    })
}
