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
use bw_core::ports::{JobRecord, ResourceRecord, StateWrite, Trashed};

use crate::{Engine, fresh};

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

/// What [`Engine::restore`] brought back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restored {
    pub jobs: Vec<JobRecord>,
    /// The restored jobs whose files did not come back: a file has the name
    /// now, so the file stays in the Trash, or the Trash no longer holds it.
    pub files_not_restored: Vec<JobId>,
}

/// Removals whose undo window is open.
#[derive(Debug, Default)]
pub(crate) struct Removals {
    open: Mutex<HashMap<RemovalId, Held>>,
}

#[derive(Debug)]
pub(crate) struct Held {
    until: Instant,
    pub jobs: Vec<Removed>,
}

impl Removals {
    pub fn hold(&self, id: RemovalId, held: Held) {
        self.lock().insert(id, held);
    }

    /// Removal `id`, while its window is open at `now`.
    pub fn take(&self, id: RemovalId, now: Instant) -> Option<Held> {
        let mut open = self.lock();
        close_by(&mut open, now);
        open.remove(&id)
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
    open.retain(|_, held| now < held.until);
}

impl Engine {
    /// Keeps `removed` for [`Engine::restore`] until the undo window closes;
    /// `None` when there is nothing to keep.
    pub fn keep_for_undo(&self, removed: Vec<Removed>) -> Option<RemovalId> {
        if removed.is_empty() {
            return None;
        }
        let shared = &self.core.shared;
        let clock = Arc::clone(&shared.jobs.clock);
        let window = shared.settings.get().undo_window;
        let id = fresh::id(&*clock, RemovalId::from_parts);
        let until = clock.now() + window;
        shared.removals.hold(id, Held { until, jobs: removed });
        let core = Arc::downgrade(&self.core);
        tokio::spawn(async move {
            clock.sleep(window).await;
            if let Some(core) = core.upgrade() {
                core.shared.removals.close(clock.now());
            }
        });
        Some(id)
    }
}
