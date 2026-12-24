//! Undo for `job.remove` (FEATURES §5.1 "Confirmation dialogs"). The engine
//! keeps removed jobs in memory, never on disk, for `undo_window` on its
//! clock; the removal is final once the window closes or the engine stops,
//! so a crash leaves nothing to recover.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bw_core::ids::{JobId, QueueId, RemovalId};
use bw_core::job::State;
use bw_core::log::LoggedEntry;
use bw_core::path::TargetPath;
use bw_core::ports::{DomainEvent, JobRecord, ResourceRecord, StateWrite, Trashed};
use bw_core::scheduler::holds_slot;

use crate::claims::{Claim, claims_at, file_claims};
use crate::{AppError, Engine, category, fresh, jobs};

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
    /// A torrent's files, each with how it left for the Trash.
    pub(crate) files: Vec<(TargetPath, Trashed)>,
}

impl Removed {
    /// What it holds: its name, and a torrent job's placed files.
    fn claims(&self) -> Result<Vec<Claim>, AppError> {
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
    jobs: Vec<Removed>,
}

impl Removals {
    fn hold(&self, id: RemovalId, held: Held) {
        self.lock().insert(id, held);
    }

    /// Removal `id`, while its window is open at `now`.
    fn take(&self, id: RemovalId, now: Instant) -> Option<Held> {
        let mut open = self.lock();
        close_by(&mut open, now);
        open.remove(&id)
    }

    /// Forgets every removal whose window closed by `now`.
    fn close(&self, now: Instant) {
        close_by(&mut self.lock(), now);
    }

    /// What removed jobs hold while Undo can bring them back: a torrent
    /// job's folder and part store too.
    pub fn held_claims(&self, now: Instant) -> Result<Vec<Claim>, AppError> {
        let mut open = self.lock();
        close_by(&mut open, now);
        let mut claims = Vec::new();
        for removed in open.values().flat_map(|held| &held.jobs) {
            claims.extend(removed.claims()?);
        }
        Ok(claims)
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

    /// Brings back the jobs of removal `id` where they were in their queues,
    /// then their files from the Trash. A job that was running queues again;
    /// one whose queue is gone joins the default queue.
    pub async fn restore(&self, id: RemovalId) -> Result<Restored, AppError> {
        let shared = &self.core.shared;
        let now = shared.jobs.clock.now();
        let held = shared
            .removals
            .take(id, now)
            .ok_or(AppError::UnknownRemoval(id))?;
        let jobs = match self.put_back(&held.jobs).await {
            Ok(jobs) => jobs,
            Err(error) => {
                shared.removals.hold(id, held);
                return Err(error);
            }
        };
        self.core.kick();
        let mut files_not_restored = Vec::new();
        for removed in &held.jobs {
            if !self.untrash(removed).await {
                files_not_restored.push(removed.job.id);
            }
        }
        Ok(Restored {
            jobs,
            files_not_restored,
        })
    }

    /// Stores the removed jobs again, in one batch, and announces them. A
    /// job whose category is gone takes the one the rules give it, under
    /// the jobs lock, as when it is added.
    async fn put_back(&self, removed: &[Removed]) -> Result<Vec<JobRecord>, AppError> {
        let shared = &self.core.shared;
        let jobs = &shared.jobs;
        let queues: HashSet<QueueId> = jobs.state.queues().await?.iter().map(|queue| queue.id).collect();
        let held = jobs.hold().await;
        let settings = shared.settings.get();
        let returned: Vec<JobRecord> = removed
            .iter()
            .map(|one| {
                let mut job = returning(&one.job, &queues, self.default_queue);
                category::keep_known(&mut job, &settings);
                job
            })
            .collect();
        let writes = removed
            .iter()
            .zip(&returned)
            .flat_map(|(one, job)| writes(one, job));
        held.commit(writes.collect()).await?;
        drop(held);
        for job in &returned {
            let added = DomainEvent::JobAdded {
                job: job.id,
                queue: job.queue,
            };
            jobs.events.publish(added);
        }
        Ok(returned)
    }

    /// Whether the job's files are out of the Trash, or never went there.
    async fn untrash(&self, removed: &Removed) -> bool {
        let files = removed.files.iter().map(|(file, trashed)| (file, Some(trashed)));
        let all = std::iter::once((&removed.target, removed.trashed.as_ref())).chain(files);
        let mut is_back = true;
        for (file, trashed) in all {
            is_back &= self.untrash_one(file, trashed).await;
        }
        is_back
    }

    async fn untrash_one(&self, file: &TargetPath, trashed: Option<&Trashed>) -> bool {
        let storage = &self.core.shared.storage;
        match trashed {
            None => true,
            Some(Trashed::Final) => false,
            Some(Trashed::Restorable(trashed)) => storage.restore(trashed, file).await.is_ok(),
        }
    }
}

/// The job as it comes back: in a queue that exists, and queued again if
/// its removal stopped it mid-run.
fn returning(job: &JobRecord, queues: &HashSet<QueueId>, default_queue: QueueId) -> JobRecord {
    let mut job = job.clone();
    if !queues.contains(&job.queue) {
        job.queue = default_queue;
    }
    if holds_slot(job.state) {
        job.state = State::Queued;
        job.started_at = None;
        job.retry_at = None;
    }
    job
}

fn writes(removed: &Removed, job: &JobRecord) -> Vec<StateWrite> {
    // The removal deleted the job's checksums with it.
    let mut writes = jobs::stored(job, &[]);
    writes.extend(removed.resources.iter().cloned().map(StateWrite::PutResource));
    writes.extend(removed.stored.iter().cloned());
    writes.push(StateWrite::PutLog {
        job: job.id,
        entries: removed.log.clone(),
    });
    writes
}
