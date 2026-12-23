//! Undo for `job.remove` (FEATURES §5.1 "Confirmation dialogs"). The engine
//! keeps removed jobs in memory, never on disk, for `undo_window` on its
//! clock; the removal is final once the window closes or the engine stops,
//! so a crash leaves nothing to recover.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bw_core::ids::{JobId, RemovalId};
use bw_core::log::LoggedEntry;
use bw_core::path::TargetPath;
use bw_core::ports::{JobBelongings, JobRecord, ResourceRecord, StateWrite, Trashed};

use crate::{AppError, Engine, fresh};

/// A removed job as Undo brings it back.
#[derive(Debug)]
pub struct Removed {
    pub(crate) job: JobRecord,
    pub(crate) resources: Vec<ResourceRecord>,
    /// Its segment maps and sealed request context, as the writes that put
    /// them back.
    pub(crate) stored: Vec<StateWrite>,
    /// Its log, oldest first, put back with each entry's `seq`.
    pub(crate) log: Vec<LoggedEntry>,
    /// Where its file is or will be; no other job takes this name meanwhile.
    pub(crate) target: TargetPath,
    /// How its file left for the Trash, when it did.
    pub(crate) trashed: Option<Trashed>,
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
        Self {
            job,
            resources: belongings.resources,
            stored,
            log: belongings.log,
            target,
            trashed: None,
        }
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

/// Removals Undo can bring back: each from its first commit, while its
/// call runs and then for its window.
#[derive(Debug, Default)]
pub(crate) struct Removals {
    open: Mutex<HashMap<RemovalId, Held>>,
}

#[derive(Debug)]
struct Held {
    /// When the window closes; `None` while the call that removes runs.
    until: Option<Instant>,
    jobs: Vec<Removed>,
}

impl Removals {
    /// Opens removal `id`, empty and with no window yet.
    pub fn open(&self, id: RemovalId) {
        let held = Held {
            until: None,
            jobs: Vec::new(),
        };
        self.lock().insert(id, held);
    }

    /// Opens removal `id` again for a call that adds to it, while its
    /// window is open at `now`; its window starts again when that call
    /// ends. Whether it could.
    pub fn reopen(&self, id: RemovalId, now: Instant) -> bool {
        let mut open = self.lock();
        close_by(&mut open, now);
        let held = open.get_mut(&id).filter(|held| held.until.is_some());
        held.map(|held| held.until = None).is_some()
    }

    /// Adds the records of a batch about to be stored, so their names are
    /// held before the jobs leave the list.
    pub fn add(&self, id: RemovalId, removed: Vec<Removed>) {
        if let Some(held) = self.lock().get_mut(&id) {
            held.jobs.extend(removed);
        }
    }

    /// Keeps, of the last `count` records of `id`, those `keep` says can
    /// come back, as it settles each.
    pub fn settle_last(&self, id: RemovalId, count: usize, mut keep: impl FnMut(&mut Removed) -> bool) {
        if let Some(held) = self.lock().get_mut(&id) {
            let first = held.jobs.len().saturating_sub(count);
            let mut index = 0;
            held.jobs.retain_mut(|removed| {
                index += 1;
                index <= first || keep(removed)
            });
        }
    }

    /// Starts the window of `id`, to close at `until`; forgets it instead
    /// when it holds nothing. Whether it holds any.
    fn start_window(&self, id: RemovalId, until: Instant) -> bool {
        let mut open = self.lock();
        let Some(held) = open.get_mut(&id) else {
            return false;
        };
        if held.jobs.is_empty() {
            open.remove(&id);
            return false;
        }
        held.until = Some(until);
        true
    }

    /// Forgets removal `id`, as a final removal does once its files are dealt with.
    fn forget(&self, id: RemovalId) {
        self.lock().remove(&id);
    }

    /// What `make` makes of the first `count` records of removal `id`,
    /// while its window is open at `now`; `None` when it is not.
    pub fn peek<T>(
        &self,
        id: RemovalId,
        count: usize,
        now: Instant,
        make: impl FnOnce(&[Removed]) -> T,
    ) -> Option<T> {
        let mut open = self.lock();
        close_by(&mut open, now);
        let held = open.get(&id).filter(|held| held.until.is_some())?;
        Some(make(&held.jobs[..count.min(held.jobs.len())]))
    }

    /// Takes the first `count` records of removal `id` out, as their jobs
    /// are back on the list; forgets `id` once it holds none.
    pub fn take_first(&self, id: RemovalId, count: usize) -> Vec<Removed> {
        let mut open = self.lock();
        let Some(held) = open.get_mut(&id) else {
            return Vec::new();
        };
        let taken = held.jobs.drain(..count.min(held.jobs.len())).collect();
        if held.jobs.is_empty() {
            open.remove(&id);
        }
        taken
    }

    /// How many records removal `id` still holds.
    pub fn left(&self, id: RemovalId) -> usize {
        self.lock().get(&id).map_or(0, |held| held.jobs.len())
    }

    /// Forgets every removal whose window closed by `now`.
    fn close(&self, now: Instant) {
        close_by(&mut self.lock(), now);
    }

    /// The names removed jobs keep while Undo can bring them back.
    pub fn held_targets(&self, now: Instant) -> Vec<TargetPath> {
        let mut open = self.lock();
        close_by(&mut open, now);
        let jobs = open.values().flat_map(|held| &held.jobs);
        jobs.map(|removed| removed.target.clone()).collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<RemovalId, Held>> {
        self.open.lock().expect("removals lock")
    }
}

fn close_by(open: &mut HashMap<RemovalId, Held>, now: Instant) {
    open.retain(|_, held| held.until.is_none_or(|until| now < until));
}

/// A removal being made: its records are held from each batch's commit,
/// and its window starts once the call ends, however it ends.
pub(crate) struct OpenUndo {
    engine: Engine,
    pub id: RemovalId,
    is_final: bool,
    is_ended: bool,
}

impl Drop for OpenUndo {
    fn drop(&mut self) {
        if !self.is_ended {
            self.end();
        }
    }
}

impl OpenUndo {
    /// Starts the window, or forgets a final removal; the id when Undo can
    /// bring any job back.
    pub fn finish(mut self) -> Option<RemovalId> {
        self.end()
    }

    fn end(&mut self) -> Option<RemovalId> {
        self.is_ended = true;
        let removals = &self.engine.core.shared.removals;
        if self.is_final {
            removals.forget(self.id);
            return None;
        }
        self.engine.start_window(self.id).then_some(self.id)
    }
}

impl Engine {
    /// A new removal for Undo to bring back; with `is_final`, as for
    /// forgotten jobs, it only holds their names until their files are
    /// dealt with.
    pub(crate) fn open_undo(&self, is_final: bool) -> OpenUndo {
        let id = fresh::id(&*self.core.shared.jobs.clock, RemovalId::from_parts);
        self.core.shared.removals.open(id);
        OpenUndo {
            engine: self.clone(),
            id,
            is_final,
            is_ended: false,
        }
    }

    /// Removal `id` again, for a call whose jobs join it.
    pub(crate) fn reopen_undo(&self, id: RemovalId) -> Result<OpenUndo, AppError> {
        let shared = &self.core.shared;
        if !shared.removals.reopen(id, shared.jobs.clock.now()) {
            return Err(AppError::UnknownRemoval(id));
        }
        Ok(OpenUndo {
            engine: self.clone(),
            id,
            is_final: false,
            is_ended: false,
        })
    }

    /// Starts the undo window of `id` on the engine's clock; false when it
    /// holds nothing to bring back.
    fn start_window(&self, id: RemovalId) -> bool {
        let shared = &self.core.shared;
        let clock = Arc::clone(&shared.jobs.clock);
        let window = shared.settings.get().undo_window;
        if !shared.removals.start_window(id, clock.now() + window) {
            return false;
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
        true
    }
}
