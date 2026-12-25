//! Removed jobs are kept in memory, never on disk, so a removal is final
//! once its window closes or the engine stops.

use std::sync::Arc;

use bw_core::ids::{JobId, RemovalId};
use bw_core::log::LoggedEntry;
use bw_core::path::TargetPath;
use bw_core::ports::{JobBelongings, JobRecord, ResourceRecord, StateWrite, Trashed};

use crate::claims::{Claim, claims_at, file_claims};
use crate::{AppError, Engine, fresh};

#[derive(Debug)]
pub struct Removed {
    pub(crate) job: JobRecord,
    pub(crate) resources: Vec<ResourceRecord>,
    pub(crate) stored: Vec<StateWrite>,
    pub(crate) log: Vec<LoggedEntry>,
    /// No other job takes this name meanwhile.
    pub(crate) target: TargetPath,
    pub(crate) trashed: Option<Trashed>,
    pub(crate) files: Vec<(TargetPath, Trashed)>,
    /// Its batch has dealt with its data, so a restore may take it.
    pub(crate) is_settled: bool,
}

impl Removed {
    pub(crate) fn of(job: JobRecord, belongings: JobBelongings, target: TargetPath) -> Self {
        let id = job.id;
        let maps = belongings.segment_maps.into_iter();
        let mut stored: Vec<StateWrite> = maps
            .map(|(resource, map)| StateWrite::PutSegmentMap { resource, map })
            .collect();
        if let Some(sealed) = belongings.request_context {
            stored.push(StateWrite::PutRequestContext { job: id, sealed });
        }
        if let Some(response) = belongings.last_response {
            stored.push(StateWrite::PutLastResponse { job: id, response });
        }
        if let Some(torrent) = belongings.torrent {
            let torrent = Box::new(torrent);
            stored.push(StateWrite::PutTorrent { job: id, torrent });
        }
        if let Some(progress) = belongings.torrent_progress {
            let progress = Box::new(progress);
            stored.push(StateWrite::PutTorrentProgress { job: id, progress });
        }
        Self {
            job,
            resources: belongings.resources,
            stored,
            log: belongings.log,
            target,
            trashed: None,
            files: Vec::new(),
            is_settled: false,
        }
    }
}

impl Removed {
    pub(crate) fn claims(&self) -> Result<Vec<Claim>, AppError> {
        let mut claims = claims_at(&self.target, &self.job)?;
        let folder = self.target.as_path().parent().unwrap_or(self.target.as_path());
        for write in &self.stored {
            if let StateWrite::PutTorrent { torrent, .. } = write {
                claims.extend(file_claims(folder, torrent)?);
            }
        }
        Ok(claims)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restored {
    pub jobs: Vec<JobRecord>,
    pub files_not_restored: Vec<JobId>,
    pub remaining: usize,
    pub failure: Option<AppError>,
}

pub(crate) struct UndoUse {
    engine: Engine,
    pub id: RemovalId,
    is_ended: bool,
}

impl Drop for UndoUse {
    fn drop(&mut self) {
        if !self.is_ended {
            self.end();
        }
    }
}

impl UndoUse {
    pub fn finish(mut self) -> Option<RemovalId> {
        let has_jobs = self.engine.core.shared.removals.can_restore(self.id);
        self.end();
        has_jobs.then_some(self.id)
    }

    fn end(&mut self) {
        self.is_ended = true;
        self.engine.release_undo(self.id);
    }
}

impl Engine {
    pub(crate) fn open_undo(&self, is_final: bool) -> UndoUse {
        let id = fresh::id(&*self.core.shared.jobs.clock, RemovalId::from_parts);
        self.core.shared.removals.open(id, is_final);
        self.undo_use(id)
    }

    pub(crate) fn use_undo(&self, id: RemovalId) -> Result<UndoUse, AppError> {
        let shared = &self.core.shared;
        if !shared.removals.use_open(id, shared.jobs.clock.now()) {
            return Err(AppError::UnknownRemoval(id));
        }
        Ok(self.undo_use(id))
    }

    fn undo_use(&self, id: RemovalId) -> UndoUse {
        UndoUse {
            engine: self.clone(),
            id,
            is_ended: false,
        }
    }

    fn release_undo(&self, id: RemovalId) {
        let shared = &self.core.shared;
        let clock = Arc::clone(&shared.jobs.clock);
        let window = shared.settings.get().undo_window;
        if !shared.removals.release(id, clock.now() + window) {
            return;
        }
        let core = Arc::downgrade(&self.core);
        // A call dropped as the runtime shuts down leaves no timer to run.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                clock.sleep(window).await;
                if let Some(core) = core.upgrade() {
                    core.shared.removals.close(clock.now());
                }
            });
        }
    }
}
