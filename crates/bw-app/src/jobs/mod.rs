//! Job records and their state transitions. Every change to a job goes
//! through here under one lock, so a command and a running transfer never
//! overwrite each other's update.

use std::sync::Arc;

use bw_core::checksum::Checksum;
use bw_core::ids::JobId;
use bw_core::job::{Event, State, transition};
use bw_core::job_texts::GivenTexts;
use bw_core::log::{JobLog, LogEvent};
use bw_core::ports::{ClockPort, DomainEvent, EventSink, JobRecord, StatePort, StateWrite};
use bw_core::scheduler::holds_slot;
use bw_core::time::Timestamp;
use bw_core::trusted_time::{Reading, TrustedTime};
use tokio::sync::{Mutex, broadcast};

use crate::bandwidth::{Bandwidth, Paced};
use crate::gateway::Gateway;
use crate::progress::Progress;
use crate::{AppError, log};

mod arrange;
mod completion;
mod held;
mod running;
mod trust;

pub(crate) use arrange::Edit;
pub use arrange::Placement;
use running::{Running, Waiting};

/// Warnings kept for a log writer that falls behind.
const WARNINGS_KEPT: usize = 16;

/// A state change with the edits and writes that go with it.
pub(crate) struct Change<F> {
    pub event: Event,
    pub command: &'static str,
    pub edit: F,
    pub extra: Vec<StateWrite>,
    /// Logged before the entry the change itself logs, at its time.
    pub notes: Vec<LogEvent>,
}

pub(crate) struct Jobs {
    pub state: Arc<dyn StatePort>,
    pub events: Arc<dyn EventSink>,
    pub clock: Arc<dyn ClockPort>,
    /// The download limiter, which paces the jobs' transfers.
    pub bandwidth: Arc<Bandwidth>,
    /// What the wall clock is believed to read, loaded from the store at
    /// its first use and kept. `None` until loaded.
    belief: std::sync::Mutex<Option<TrustedTime>>,
    /// Held while the belief is loaded, so it is loaded once.
    loading: Mutex<()>,
    /// Lines for the engine's log, sent as they happen.
    pub warnings: broadcast::Sender<String>,
    /// The receiver made with `warnings`, for the first `Engine::warnings`.
    pub(crate) first_warnings: std::sync::Mutex<Option<broadcast::Receiver<String>>>,
    lock: Mutex<()>,
    running: Running,
}

impl Jobs {
    pub fn new(state: Arc<dyn StatePort>, events: Arc<dyn EventSink>, clock: Arc<dyn ClockPort>) -> Self {
        let (warnings, first_warnings) = broadcast::channel(WARNINGS_KEPT);
        Self {
            bandwidth: Arc::new(Bandwidth::new(Arc::clone(&clock))),
            state,
            events,
            clock,
            belief: std::sync::Mutex::default(),
            loading: Mutex::new(()),
            warnings,
            first_warnings: std::sync::Mutex::new(Some(first_warnings)),
            lock: Mutex::new(()),
            running: Running::default(),
        }
    }

    /// The wall clock now, with the time since boot it was read at.
    pub fn reading(&self) -> Reading {
        Reading {
            wall: self.clock.wall(),
            at: self.clock.since_boot(),
        }
    }

    pub async fn get(&self, id: JobId) -> Result<JobRecord, AppError> {
        self.state.job(id).await?.ok_or(AppError::UnknownJob(id))
    }

    /// The job and its log as one change left them, never between a
    /// change and its entry: a change stores both in one batch, and the
    /// store reads both at once.
    pub async fn with_log(&self, id: JobId, after: Option<u64>) -> Result<(JobRecord, JobLog), AppError> {
        let read = self.state.job_with_log(id, after).await?;
        read.ok_or(AppError::UnknownJob(id))
    }

    /// Moves the job through `event`, stores it, and publishes the change.
    /// The caller carries out the work the new state implies; phase 1 runs
    /// the single-stream subset of the transition's effects.
    pub async fn apply(&self, id: JobId, event: Event, command: &'static str) -> Result<JobRecord, AppError> {
        let change = Change {
            event,
            command,
            edit: |_: &mut JobRecord| {},
            extra: Vec::new(),
            notes: Vec::new(),
        };
        self.apply_change(id, change).await
    }

    /// Like [`Jobs::apply`], also editing the record and storing `extra`
    /// writes in the same batch; nothing changes when the event does not apply.
    /// A change of state drops the previous failure's message and shortfall,
    /// and the time of the retry it waited for.
    pub async fn apply_change(
        &self,
        id: JobId,
        change: Change<impl FnOnce(&mut JobRecord)>,
    ) -> Result<JobRecord, AppError> {
        let _guard = self.lock.lock().await;
        let mut job = self.get(id).await?;
        let previous = job.state;
        let current = allowed(&job, change.event, change.command)?;
        if previous != current {
            forget_the_last_state(&mut job);
        }
        let before = edited(&mut job, change.edit);
        job.state = current;
        let (at, placed) = self.stamp_change(&mut job, previous).await?;
        let logged = log::transition(change.event, previous, &job);
        let waiting = Waiting::take(self.progress(id));
        let mut writes = change.extra;
        writes.extend(stored(&job, &before));
        writes.extend(placed);
        writes.extend(waiting.writes(id));
        let notes = change.notes.into_iter().chain(logged);
        writes.extend(notes.map(|event| log::note(id, at, event)));
        if let Err(error) = self.state.commit(writes).await {
            waiting.restore();
            return Err(error.into());
        }
        self.bandwidth.follow(&job);
        if previous != current {
            self.events.publish(DomainEvent::JobState {
                job: id,
                previous,
                current,
                at,
            });
        }
        Ok(job)
    }

    /// Changes fields other than the state, with `extra` writes in the same batch.
    pub async fn update(
        &self,
        id: JobId,
        change: impl FnOnce(&mut JobRecord),
        extra: Vec<StateWrite>,
    ) -> Result<JobRecord, AppError> {
        let _guard = self.lock.lock().await;
        let mut job = self.get(id).await?;
        let before = edited(&mut job, change);
        let mut writes = extra;
        writes.extend(stored(&job, &before));
        self.state.commit(writes).await?;
        self.bandwidth.follow(&job);
        Ok(job)
    }

    /// Changes each of `ids` alike, with `extra` writes, in one batch;
    /// changes none when an id is unknown.
    pub async fn update_many(
        &self,
        ids: &[JobId],
        change: impl Fn(&mut JobRecord),
        extra: Vec<StateWrite>,
    ) -> Result<Vec<JobRecord>, AppError> {
        let _guard = self.lock.lock().await;
        let mut changed = Vec::with_capacity(ids.len());
        let mut writes = Vec::new();
        for id in ids {
            let mut job = self.get(*id).await?;
            let before = edited(&mut job, &change);
            writes.extend(stored(&job, &before));
            changed.push(job);
        }
        writes.extend(extra);
        self.state.commit(writes).await?;
        changed.iter().for_each(|job| self.bandwidth.follow(job));
        Ok(changed)
    }

    /// `id`'s protocol paced under the queue and the own limit its record
    /// has, read under the lock every change takes, so none lands between
    /// the read and the join.
    pub async fn paced(&self, id: JobId, protocol: Gateway) -> Result<Paced, AppError> {
        let _guard = self.lock.lock().await;
        let job = self.get(id).await?;
        Ok(Paced::new(&self.bandwidth, &job, protocol))
    }

    /// Stores each job's completed bytes, with its segment map when it has
    /// one and the log entries its connections noted, in one transaction.
    /// Jobs removed meanwhile are skipped.
    pub async fn checkpoint(
        &self,
        entries: Vec<(Arc<Progress>, u64, Vec<StateWrite>)>,
    ) -> Result<(), AppError> {
        let _guard = self.lock.lock().await;
        let mut writes = Vec::new();
        let mut taken = Vec::new();
        for (progress, completed_bytes, extra) in entries {
            let Some(mut job) = self.state.job(progress.job).await? else {
                continue;
            };
            job.completed_bytes = completed_bytes;
            writes.push(StateWrite::put_job(job));
            writes.extend(extra);
            let waiting = Waiting::take(Some(Arc::clone(&progress)));
            writes.extend(waiting.writes(progress.job));
            taken.push(waiting);
        }
        let stored = self.state.commit(writes).await;
        if stored.is_err() {
            taken.into_iter().for_each(Waiting::restore);
        }
        stored.map_err(AppError::from)
    }

    /// Stores a write that does not touch a job's row, such as `DeleteJob`.
    pub async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), AppError> {
        self.hold().await.commit(writes).await
    }

    /// The position after every job's.
    pub async fn next_position(&self) -> Result<i64, AppError> {
        let jobs = self.state.jobs(None).await?;
        Ok(jobs.last().map_or(0, |job| job.position + 1))
    }
}

/// The writes that store `job`: its row, and its checksums when they
/// differ from `before`, so a change that leaves them alone never rewrites them.
pub(crate) fn stored(job: &JobRecord, before: &[Checksum]) -> Vec<StateWrite> {
    let mut writes = vec![StateWrite::put_job(job.clone())];
    if job.checksums != before {
        writes.push(StateWrite::PutChecksums {
            job: job.id,
            checksums: job.checksums.clone(),
        });
    }
    writes
}

/// Drops the previous state's failure message and shortfall, and the time
/// of the retry it waited for.
fn forget_the_last_state(job: &mut JobRecord) {
    job.error_message = None;
    job.error_detail = None;
    job.error_challenge = None;
    job.disk_full = None;
    job.retry_at = None;
}

/// Notes when the job completed, and when a run that holds a queue slot
/// starts or ends; an ended run adds to the job's elapsed time.
fn stamp(job: &mut JobRecord, previous: State, at: Timestamp) {
    if job.state == State::Complete {
        job.completed_at = Some(at);
    }
    match (holds_slot(previous), holds_slot(job.state)) {
        (false, true) => job.started_at = Some(at),
        (true, false) => {
            let run = job.started_at.take().map_or(0, |start| at.0 - start.0);
            job.elapsed_seconds += u64::try_from(run).unwrap_or(0);
        }
        _ => {}
    }
}

/// The state `event` moves `job` to, or `NotAllowed` naming `command`
/// when its state does not take it.
pub(crate) fn allowed(job: &JobRecord, event: Event, command: &'static str) -> Result<State, AppError> {
    transition(job.state, event)
        .map(|(current, _effects)| current)
        .map_err(|_| AppError::NotAllowed {
            job: job.id,
            state: job.state,
            command,
        })
}

/// Applies `edit` to `job`, bounding the texts it gave as they are stored;
/// the checksums the job had before.
fn edited(job: &mut JobRecord, edit: impl FnOnce(&mut JobRecord)) -> Vec<Checksum> {
    let before = job.checksums.clone();
    let given = GivenTexts::of(job);
    edit(job);
    given.bound(job);
    before
}
