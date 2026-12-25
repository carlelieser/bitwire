//! Pausing and resuming jobs named by id, commands on every job at once
//! (`engine.pauseAll`, `engine.resumeAll`), and stopping the engine
//! (ARCHITECTURE §6.2, §9.2, §14).

use std::sync::atomic::Ordering;

use bw_core::ids::JobId;
use bw_core::job::{Event, PauseReason, ResumeScope, State};
use bw_core::log::LogEvent;
use bw_core::ports::JobRecord;
use bw_core::scheduler::holds_slot;

use crate::actor::Stop;
use crate::bulk::{self, Bulk};
use crate::jobs::{Change, Jobs};
use crate::{AppError, Engine, link_logins, log};

impl Engine {
    /// Pauses the jobs of `ids` that can pause; skips the rest (§9.2).
    pub async fn pause_jobs(&self, ids: &[JobId]) -> Result<Bulk<JobRecord>, AppError> {
        self.pause_many(ids, PauseReason::User, "job.pause").await
    }

    /// Queues again the jobs of `ids` that are paused; skips the rest.
    pub async fn resume_jobs(&self, ids: &[JobId]) -> Result<Bulk<JobRecord>, AppError> {
        self.resume_many(ids, ResumeScope::Job, "job.resume").await
    }

    /// Pauses every unfinished job that is not paused already; returns
    /// them, and those it skipped. A job a removal has marked is skipped,
    /// and paused as the removal lets it go, if it stays.
    pub async fn pause_all(&self) -> Result<Bulk<JobRecord>, AppError> {
        let shared_jobs = &self.core.shared.jobs;
        let jobs = shared_jobs.overlaid(shared_jobs.state.jobs(None).await?);
        let is_running =
            |job: &JobRecord| !job.state.is_terminal() && !matches!(job.state, State::Paused { .. });
        let ids: Vec<JobId> = jobs
            .iter()
            .filter(|job| is_running(job))
            .map(|job| job.id)
            .collect();
        // A job that finished meanwhile stays as it is.
        self.pause_many(&ids, PauseReason::All, "engine.pauseAll").await
    }

    /// Pauses the jobs of `ids` that `engine.pauseAll` passed over while a
    /// removal had them marked.
    pub(crate) async fn pause_passed_over(&self, ids: &[JobId]) -> Result<Bulk<JobRecord>, AppError> {
        self.pause_many(ids, PauseReason::All, "engine.pauseAll").await
    }

    /// Queues again the jobs `pause_all` paused; returns them.
    pub async fn resume_all(&self) -> Result<Vec<JobRecord>, AppError> {
        let jobs = self.core.shared.jobs.state.jobs(None).await?;
        let is_held = |job: &JobRecord| {
            matches!(
                job.state,
                State::Paused {
                    reason: PauseReason::All,
                    ..
                }
            )
        };
        let ids: Vec<JobId> = jobs.iter().filter(|job| is_held(job)).map(|job| job.id).collect();
        Ok(self
            .resume_many(&ids, ResumeScope::All, "engine.resumeAll")
            .await?
            .done)
    }

    async fn pause_many(
        &self,
        ids: &[JobId],
        reason: PauseReason,
        command: &'static str,
    ) -> Result<Bulk<JobRecord>, AppError> {
        let jobs = &self.core.shared.jobs;
        let paused = bulk::run(ids, self.batching(), |batch| async move {
            let paused = jobs
                .apply_many(changes(batch, Event::Pause(reason), command))
                .await?;
            paused
                .done
                .iter()
                .for_each(|job| self.core.stop(job.id, Stop::Pause));
            Ok(paused)
        });
        let paused = paused.await?;
        self.core.kick();
        Ok(paused)
    }

    async fn resume_many(
        &self,
        ids: &[JobId],
        scope: ResumeScope,
        command: &'static str,
    ) -> Result<Bulk<JobRecord>, AppError> {
        let jobs = &self.core.shared.jobs;
        let resume = |batch| jobs.apply_many(changes(batch, Event::Resume(scope), command));
        let resumed = bulk::run(ids, self.batching(), resume).await?;
        self.core.kick();
        Ok(resumed)
    }

    /// Starts no more jobs or batches, waits for the batches that run, and
    /// waits while every running job checkpoints and closes its file. Their
    /// state is left as it is, so the next start queues them again; each
    /// logs that the engine quit. A stop asked while another runs keeps the
    /// first one's bound and returns with it. A retention pass under way
    /// ends once the job it is removing is gone, and is awaited; then the
    /// wall clock is taken in, so the run's running time to its end counts
    /// toward a reading watched (FEATURES F-3.4). A scrub the store's mark
    /// says is owed runs, within its checkpoint's retries; from the stop's
    /// start no other scrub starts, and one under way ends its attempt,
    /// waits for no retry, and is waited out first (ARCHITECTURE §7.3).
    pub async fn stop(&self) {
        self.stop_as(Exit::Clean).await;
    }

    /// As [`Engine::stop`], for an exit forced by a signal or by the
    /// system: an owed scrub is not tried again, so none of its retries is
    /// waited on, and it stays owed for the next start (ARCHITECTURE §7.3).
    pub async fn stop_forced(&self) {
        self.stop_as(Exit::Forced).await;
    }

    async fn stop_as(&self, exit: Exit) {
        self.core.is_stopping.store(true, Ordering::SeqCst);
        self.core.retention.notify_one();
        let now = self.core.shared.jobs.clock.now();
        self.core
            .stop_asked
            .send_if_modified(|asked| asked.is_none() && asked.replace(now).is_none());
        let _stopping = self.core.stopping.lock().await;
        self.until_batches_end().await;
        let running: Vec<_> = std::mem::take(&mut *self.core.lock_running())
            .into_values()
            .collect();
        for job in &running {
            job.stop.send_replace(Some(Stop::Pause));
        }
        for job in running {
            // Each transfer's outcome is moot once the engine stops.
            drop(job.task.await);
        }
        let pass = self.core.retention_pass.lock().await;
        self.note_the_time().await;
        drop(pass);
        if exit == Exit::Clean {
            link_logins::scrub::at_exit(&self.core.shared).await;
        }
        self.core.shared.jobs.flush_held().await;
        // A job that is not logged as stopped reads as interrupted at the
        // next start, which is what a crash leaves.
        drop(log_stopped(&self.core.shared.jobs).await);
    }
}

/// How the engine's process ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Exit {
    /// Asked for: by a client, by the idle exit, or by the person.
    Clean,
    /// Forced by a signal or by the system.
    Forced,
}

/// A change of state that edits nothing else.
type StateOnly = Change<fn(&mut JobRecord)>;

/// The same event for each job of `batch`, with nothing else changed.
fn changes(batch: &[JobId], event: Event, command: &'static str) -> Vec<(JobId, StateOnly)> {
    let change = |id: &JobId| {
        let change = Change {
            event,
            command,
            edit: (|_| {}) as fn(&mut JobRecord),
            extra: Vec::new(),
            notes: Vec::new(),
        };
        (*id, change)
    };
    batch.iter().map(change).collect()
}

/// Logs `stopped` for each job left holding a slot.
async fn log_stopped(jobs: &Jobs) -> Result<(), AppError> {
    let at = jobs.clock.wall();
    let left = jobs
        .state
        .jobs(None)
        .await?
        .into_iter()
        .filter(|job| holds_slot(job.state));
    let writes = left.map(|job| log::note(job.id, at, LogEvent::Stopped));
    jobs.commit(writes.collect()).await
}
