//! Commands on every job at once: `engine.pauseAll`, `engine.resumeAll`,
//! and stopping the engine (ARCHITECTURE §6.2, §14).

use std::sync::atomic::Ordering;

use bw_core::job::{Event, PauseReason, ResumeScope, State};
use bw_core::log::LogEvent;
use bw_core::ports::JobRecord;
use bw_core::scheduler::holds_slot;

use crate::actor::Stop;
use crate::jobs::Jobs;
use crate::{AppError, Engine, log};

impl Engine {
    /// Pauses every unfinished job that is not paused already; returns them.
    pub async fn pause_all(&self) -> Result<Vec<JobRecord>, AppError> {
        let shared = &self.core.shared;
        let mut paused = Vec::new();
        for job in shared.jobs.state.jobs(None).await? {
            if job.state.is_terminal() || matches!(job.state, State::Paused { .. }) {
                continue;
            }
            let pause = Event::Pause(PauseReason::All);
            // A job that finished meanwhile stays as it is.
            if let Ok(job) = shared.jobs.apply(job.id, pause, "engine.pauseAll").await {
                self.core.stop(job.id, Stop::Pause);
                paused.push(job);
            }
        }
        self.core.kick();
        Ok(paused)
    }

    /// Queues again the jobs `pause_all` paused; returns them.
    pub async fn resume_all(&self) -> Result<Vec<JobRecord>, AppError> {
        let shared = &self.core.shared;
        let mut resumed = Vec::new();
        for job in shared.jobs.state.jobs(None).await? {
            let resume = Event::Resume(ResumeScope::All);
            let is_held = matches!(
                job.state,
                State::Paused {
                    reason: PauseReason::All,
                    ..
                }
            );
            if is_held && let Ok(job) = shared.jobs.apply(job.id, resume, "engine.resumeAll").await {
                resumed.push(job);
            }
        }
        self.core.kick();
        Ok(resumed)
    }

    /// Starts no more jobs, and waits while every running job checkpoints
    /// and closes its file. Their state is left as it is, so the next start
    /// queues them again; each logs that the engine quit. A retention pass
    /// under way ends once the job it is removing is gone, and is awaited;
    /// then the wall clock is taken in, so the run's running time to its
    /// end counts toward a reading watched (FEATURES F-3.4).
    pub async fn stop(&self) {
        self.core.is_stopping.store(true, Ordering::SeqCst);
        self.core.retention.notify_one();
        let running: Vec<_> = self
            .core
            .lock_running()
            .drain()
            .map(|(_, running)| running)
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
        // A job that is not logged as stopped reads as interrupted at the
        // next start, which is what a crash leaves.
        drop(log_stopped(&self.core.shared.jobs).await);
    }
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
