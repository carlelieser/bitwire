//! Job records and their state transitions. Every change to a job goes
//! through here under one lock, so a command and a running transfer never
//! overwrite each other's update.

use std::collections::HashSet;
use std::sync::Arc;

use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Event, State, transition};
use bw_core::log::{JobLog, LogEvent};
use bw_core::ports::{ClockPort, DomainEvent, EventSink, JobRecord, StatePort, StateWrite};
use bw_core::scheduler::holds_slot;
use bw_core::time::Timestamp;
use tokio::sync::Mutex;

use crate::{AppError, log};

/// A state change with the edits and writes that go with it.
pub(crate) struct Change<F> {
    pub event: Event,
    pub command: &'static str,
    pub edit: F,
    pub extra: Vec<StateWrite>,
    /// Logged before the entry the change itself logs, at its time.
    pub notes: Vec<LogEvent>,
}

/// Where [`Jobs::arrange`] puts jobs: first or last of all, or just
/// before another job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Top,
    Bottom,
    Before(JobId),
}

pub(crate) struct Jobs {
    pub state: Arc<dyn StatePort>,
    pub events: Arc<dyn EventSink>,
    pub clock: Arc<dyn ClockPort>,
    lock: Mutex<()>,
}

impl Jobs {
    pub fn new(state: Arc<dyn StatePort>, events: Arc<dyn EventSink>, clock: Arc<dyn ClockPort>) -> Self {
        Self {
            state,
            events,
            clock,
            lock: Mutex::new(()),
        }
    }

    pub async fn get(&self, id: JobId) -> Result<JobRecord, AppError> {
        self.state.job(id).await?.ok_or(AppError::UnknownJob(id))
    }

    /// The job and its log as one change left them, never between a
    /// change and its entry.
    pub async fn with_log(&self, id: JobId, after: Option<u64>) -> Result<(JobRecord, JobLog), AppError> {
        let _guard = self.lock.lock().await;
        let job = self.get(id).await?;
        let log = self.state.job_log(id, after).await?;
        Ok((job, log))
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
        let (current, _effects) = transition(previous, change.event).map_err(|_| AppError::NotAllowed {
            job: id,
            state: previous,
            command: change.command,
        })?;
        if previous != current {
            job.error_message = None;
            job.disk_full = None;
            job.retry_at = None;
        }
        let before = job.checksums.clone();
        (change.edit)(&mut job);
        job.state = current;
        let at = self.clock.wall();
        stamp(&mut job, previous, at);
        let logged = log::transition(change.event, previous, &job);
        let mut writes = change.extra;
        writes.extend(stored(&job, &before));
        let notes = change.notes.into_iter().chain(logged);
        writes.extend(notes.map(|event| log::note(id, at, event)));
        self.state.commit(writes).await?;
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
        let before = job.checksums.clone();
        change(&mut job);
        let mut writes = extra;
        writes.extend(stored(&job, &before));
        self.state.commit(writes).await?;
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
            let before = job.checksums.clone();
            change(&mut job);
            writes.extend(stored(&job, &before));
            changed.push(job);
        }
        writes.extend(extra);
        self.state.commit(writes).await?;
        Ok(changed)
    }

    /// Stores each job's completed bytes, with its segment map when it has
    /// one and the log entries its connections noted, in one transaction.
    /// Jobs removed meanwhile are skipped.
    pub async fn checkpoint(&self, entries: Vec<(JobId, u64, Vec<StateWrite>)>) -> Result<(), AppError> {
        let _guard = self.lock.lock().await;
        let mut writes = Vec::new();
        for (id, completed_bytes, extra) in entries {
            let Some(mut job) = self.state.job(id).await? else {
                continue;
            };
            job.completed_bytes = completed_bytes;
            writes.push(StateWrite::put_job(job));
            writes.extend(extra);
        }
        self.state.commit(writes).await.map_err(AppError::from)
    }

    /// Stores a write that does not touch a job's row, such as `DeleteJob`.
    pub async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), AppError> {
        let _guard = self.lock.lock().await;
        self.state.commit(writes).await.map_err(AppError::from)
    }

    /// The position after every job's.
    pub async fn next_position(&self) -> Result<i64, AppError> {
        let jobs = self.state.jobs(None).await?;
        Ok(jobs.last().map_or(0, |job| job.position + 1))
    }

    /// Moves `ids`, keeping their order, to `placement`, and into `queue`
    /// when given; numbers every job's position afresh. Returns the jobs
    /// whose record changed; changes none when an id is unknown.
    pub async fn arrange(
        &self,
        ids: &[JobId],
        placement: Placement,
        queue: Option<QueueId>,
    ) -> Result<Vec<JobRecord>, AppError> {
        let _guard = self.lock.lock().await;
        let chosen: HashSet<JobId> = ids.iter().copied().collect();
        let (mut moved, mut rest): (Vec<JobRecord>, Vec<JobRecord>) = self
            .state
            .jobs(None)
            .await?
            .into_iter()
            .partition(|job| chosen.contains(&job.id));
        if let Some(missing) = ids.iter().find(|id| !moved.iter().any(|job| job.id == **id)) {
            return Err(AppError::UnknownJob(*missing));
        }
        let at = slot(&rest, placement, &chosen)?;
        for job in &mut moved {
            job.queue = queue.unwrap_or(job.queue);
        }
        rest.splice(at..at, moved);
        let changed = renumber(rest, &chosen);
        self.state
            .commit(changed.iter().cloned().map(StateWrite::put_job).collect())
            .await?;
        Ok(changed)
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

/// The index in `rest` that `placement` names.
fn slot(rest: &[JobRecord], placement: Placement, chosen: &HashSet<JobId>) -> Result<usize, AppError> {
    match placement {
        Placement::Top => Ok(0),
        Placement::Bottom => Ok(rest.len()),
        Placement::Before(target) if chosen.contains(&target) => Err(AppError::InvalidInput(
            "a job cannot move before itself".to_owned(),
        )),
        Placement::Before(target) => rest
            .iter()
            .position(|job| job.id == target)
            .ok_or(AppError::UnknownJob(target)),
    }
}

/// Gives each job its index as position; returns the moved jobs and those
/// whose position changed.
fn renumber(jobs: Vec<JobRecord>, chosen: &HashSet<JobId>) -> Vec<JobRecord> {
    let mut changed = Vec::new();
    for (index, mut job) in jobs.into_iter().enumerate() {
        let position = i64::try_from(index).unwrap_or(i64::MAX);
        if job.position != position || chosen.contains(&job.id) {
            job.position = position;
            changed.push(job);
        }
    }
    changed
}
