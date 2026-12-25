//! Undo for `job.remove` (FEATURES §5.1 "Confirmation dialogs"). The engine
//! keeps removed jobs in memory, never on disk, for `undo_window` on its
//! clock; the removal is final once the window closes or the engine stops.
//! A crash before a batch's file work ends leaves its files where they
//! were, with no job (ARCHITECTURE §9.2).

use std::sync::Arc;

use bw_core::ids::{JobId, RemovalId};
use bw_core::log::LoggedEntry;
use bw_core::path::TargetPath;
use bw_core::ports::{JobBelongings, JobRecord, ResourceRecord, StateWrite, Trashed};

use crate::claims::{Claim, claims_at, file_claims};
use crate::{AppError, Engine, fresh};

/// A removed job as Undo brings it back.
#[derive(Debug)]
pub struct Removed {
    pub(crate) job: JobRecord,
    pub(crate) resources: Vec<ResourceRecord>,
    /// Its segment maps, sealed request context, last response, and a
    /// torrent job's torrent and progress, as the writes that put them
    /// back.
    pub(crate) stored: Vec<StateWrite>,
    /// Its log, oldest first, put back with each entry's `seq`.
    pub(crate) log: Vec<LoggedEntry>,
    /// Where its file is or will be; no other job takes this name meanwhile.
    pub(crate) target: TargetPath,
    /// How its file left for the Trash, when it did.
    pub(crate) trashed: Option<Trashed>,
    /// A torrent's files, each with how it left for the Trash.
    pub(crate) files: Vec<(TargetPath, Trashed)>,
    /// Its batch has dealt with its data, so a restore may take it.
    pub(crate) is_settled: bool,
}

impl Removed {
    /// The job and what the store kept beside it, to be put back as it
    /// was, its file at `target`.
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
    /// What it holds while Undo can bring it back: its name, and a torrent
    /// job's placed files, wherever they went.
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

/// What [`Engine::restore`] brought back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restored {
    pub jobs: Vec<JobRecord>,
    /// The restored jobs whose files did not come back: a file has the name
    /// now, so the file stays in the Trash, or the Trash no longer holds it.
    pub files_not_restored: Vec<JobId>,
    /// How many jobs the removal still holds, which a later call with the
    /// same id brings back; none unless `failure` stopped it.
    pub remaining: usize,
    /// What refused the batch that did not come back.
    pub failure: Option<AppError>,
}

/// One use of a removal (ARCHITECTURE §9.2): while any lasts, the
/// removal stays open whatever its window, and when the last ends its
/// window starts again, however that use ends.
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
    /// Ends this use; the id when Undo can bring any of its jobs back.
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
    /// A new removal for Undo to bring back; with `is_final`, as for
    /// forgotten jobs, it only holds their names until their files are
    /// dealt with.
    pub(crate) fn open_undo(&self, is_final: bool) -> UndoUse {
        let id = fresh::id(&*self.core.shared.jobs.clock, RemovalId::from_parts);
        self.core.shared.removals.open(id, is_final);
        self.undo_use(id)
    }

    /// A use of removal `id` while it is open.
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

    /// Ends a use of `id`; when it was the last, starts its window on the
    /// engine's clock.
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
