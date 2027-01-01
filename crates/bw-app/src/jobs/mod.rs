//! Job records and their state transitions. Every change to a job goes
//! through here under one lock, so a command and a running transfer never
//! overwrite each other's update.

use std::collections::HashMap;
use std::sync::Arc;

use bw_core::checksum::Checksum;
use bw_core::ids::JobId;
use bw_core::job::{Event, State, transition};
use bw_core::log::{JobLog, LogEvent};
use bw_core::ports::{ClockPort, EventSink, JobRecord, StatePort, StateWrite};
use bw_core::scheduler::holds_slot;
use bw_core::time::Timestamp;
use bw_core::trusted_time::{Reading, TrustedTime};
use tokio::sync::{Mutex, watch};

use crate::AppError;
use crate::bandwidth::{Bandwidth, Paced};
use crate::gateway::Gateway;
use crate::views::Reading as SpeedReading;
use crate::warnings::Warnings;

mod arrange;
mod completion;
mod full;
mod held;
mod many;
mod placing;
mod removing;
mod running;
mod staged;
mod state;
mod trust;
mod write;

pub(crate) use state::PublishingState;

pub(crate) use arrange::Edit;
pub use arrange::Placement;
pub(crate) use placing::Placed;
use running::Running;

/// Latest speed readings per job, in memory only. Fed by `JobProgress`
/// from the HTTP and torrent paths; an entry is dropped when its job
/// leaves `Active` or is removed.
#[derive(Default)]
pub(crate) struct LatestReadings {
    map: std::sync::Mutex<HashMap<JobId, SpeedReading>>,
}

impl LatestReadings {
    pub(crate) fn record(&self, job: JobId, bytes_per_second: u64, connections: u32) {
        self.map.lock().expect("latest readings lock").insert(
            job,
            SpeedReading {
                bytes_per_second,
                connections,
            },
        );
    }

    pub(crate) fn forget(&self, job: JobId) {
        self.map.lock().expect("latest readings lock").remove(&job);
    }
}

impl crate::views::Readings for LatestReadings {
    fn reading(&self, job: JobId) -> Option<SpeedReading> {
        self.map.lock().expect("latest readings lock").get(&job).copied()
    }
}

pub(crate) struct Change<F> {
    pub event: Event,
    pub command: &'static str,
    pub edit: F,
    pub extra: Vec<StateWrite>,
    /// Logged before the entry the change itself logs, at its time.
    pub notes: Vec<LogEvent>,
}

pub(crate) struct Jobs {
    pub state: Arc<PublishingState>,
    pub events: Arc<dyn EventSink>,
    pub clock: Arc<dyn ClockPort>,
    pub bandwidth: Arc<Bandwidth>,
    /// What the wall clock is believed to read, loaded from the store at
    /// its first use and kept. `None` until loaded.
    belief: std::sync::Mutex<Option<TrustedTime>>,
    /// Held while the belief is loaded, so it is loaded once.
    loading: Mutex<()>,
    pub warnings: Arc<Warnings>,
    /// Changed by each commit that marked the scrub owed, for the scrub
    /// that runs soon after it.
    pub scrub_asked: watch::Sender<()>,
    lock: Mutex<()>,
    running: Running,
    removing: removing::Removing,
    placing: placing::Placing,
    full: full::StoreFull,
    pub(crate) latest_readings: Arc<LatestReadings>,
}

impl Jobs {
    pub fn state_dyn(&self) -> Arc<dyn StatePort> {
        let state: Arc<dyn StatePort> = self.state.clone();
        state
    }

    pub fn new(state: Arc<dyn StatePort>, events: Arc<dyn EventSink>, clock: Arc<dyn ClockPort>) -> Self {
        let state = Arc::new(PublishingState::new(state, Arc::clone(&events)));
        Self {
            bandwidth: Arc::new(Bandwidth::new(Arc::clone(&clock))),
            state,
            events,
            clock,
            belief: std::sync::Mutex::default(),
            loading: Mutex::new(()),
            warnings: Arc::new(Warnings::new()),
            scrub_asked: watch::Sender::new(()),
            lock: Mutex::new(()),
            running: Running::default(),
            removing: removing::Removing::default(),
            placing: placing::Placing::default(),
            full: full::StoreFull::default(),
            latest_readings: Arc::default(),
        }
    }

    pub fn reading(&self) -> Reading {
        Reading {
            wall: self.clock.wall(),
            at: self.clock.since_boot(),
        }
    }

    pub(crate) fn note_progress(&self, job: JobId, bytes_per_second: u64, connections: u32) {
        self.latest_readings.record(job, bytes_per_second, connections);
    }

    pub(crate) fn forget_reading(&self, job: JobId) {
        self.latest_readings.forget(job);
    }

    pub async fn get(&self, id: JobId) -> Result<JobRecord, AppError> {
        if let Some(held) = self.held_state(id) {
            return Ok(held);
        }
        self.state.job(id).await?.ok_or(AppError::UnknownJob(id))
    }

    /// The job and its log as one change left them, never between a
    /// change and its entry: a change stores both in one batch, and the
    /// store reads both at once.
    pub async fn with_log(&self, id: JobId, after: Option<u64>) -> Result<(JobRecord, JobLog), AppError> {
        let read = self.state.job_with_log(id, after).await?;
        let (job, log) = read.ok_or(AppError::UnknownJob(id))?;
        Ok((self.held_state(id).unwrap_or(job), log))
    }

    /// The caller carries out the work the new state implies.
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
        let job = self.get(id).await?;
        let now = self.reading();
        let staged = self.staged(job, change, now)?;
        let mut stored = self.store(vec![staged], now).await?;
        Ok(stored.remove(0))
    }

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
        self.write(writes).await?;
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
        self.write(writes).await?;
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

    /// Stores a write that does not touch a job's row, such as `DeleteJob`.
    /// Any `JobAdded`/`JobRemoved` the write implies is published by the
    /// state wrapper after the commit.
    pub async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), AppError> {
        let _ = self.hold().await.commit(writes).await?;
        Ok(())
    }

    pub async fn next_position(&self) -> Result<i64, AppError> {
        let jobs = self.state.jobs(None).await?;
        Ok(jobs.last().map_or(0, |job| job.scheduling.position + 1))
    }
}

/// The writes that store `job`: its row, and its checksums when they
/// differ from `before`, so a change that leaves them alone never rewrites them.
pub(crate) fn stored(job: &JobRecord, before: &[Checksum]) -> Vec<StateWrite> {
    let mut writes = vec![StateWrite::put_job(job.clone())];
    if job.content.checksums != before {
        writes.push(StateWrite::PutChecksums {
            job: job.id,
            checksums: job.content.checksums.clone(),
        });
    }
    writes
}

/// The failure a retry waited after stays with the retried attempt until
/// that attempt's outcome replaces or clears it.
fn forget_the_last_state(job: &mut JobRecord, current: State) {
    let is_retried_attempt = job.retry_kind().is_some() && holds_slot(current);
    if !is_retried_attempt {
        job.errors.failure = None;
    }
    job.errors.disk_full = None;
    job.scheduling.retry_at = None;
}

fn stamp(job: &mut JobRecord, previous: State, at: Timestamp) {
    if job.status.state == State::Complete {
        job.status.completed_at = Some(at);
    }
    match (holds_slot(previous), holds_slot(job.status.state)) {
        (false, true) => job.status.started_at = Some(at),
        (true, false) => {
            let run = job.status.started_at.take().map_or(0, |start| at.0 - start.0);
            job.status.elapsed_seconds += u64::try_from(run).unwrap_or(0);
        }
        _ => {}
    }
}

pub(crate) fn allowed(job: &JobRecord, event: Event, command: &'static str) -> Result<State, AppError> {
    transition(job.status.state, event)
        .map(|(current, _effects)| current)
        .map_err(|_| AppError::NotAllowed {
            job: job.id,
            state: job.status.state,
            command,
        })
}

fn edited(job: &mut JobRecord, edit: impl FnOnce(&mut JobRecord)) -> Vec<Checksum> {
    let before = job.content.checksums.clone();
    edit(job);
    before
}
