//! The task that runs one job while it holds a queue slot: attempts,
//! backoff between them, and the job's final state (ARCHITECTURE §7.1).

use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::job::{Event, PauseReason};
use bw_core::log::{LogEvent, LoggedMessage};
use bw_core::ports::{AdapterFailure, ClockPort, JobRecord, NetEnvPort, RecordedFailure};
use tokio::sync::watch;

use crate::engine::Shared;
use crate::jobs::{Change, Jobs};
use crate::retry::{Backoff, is_offline, wall_after};
use crate::transfer::{Attempt, stopped};
use crate::{AppError, disk_full, log, network_input};

/// How often a job that waits for the network checks whether it is back.
const NETWORK_POLL: Duration = Duration::from_secs(2);

/// A command that ends a running job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Pause,
}

/// Why an attempt ended before the job completed.
#[derive(Debug)]
pub(crate) enum Halt {
    Stopped(Stop),
    Failure {
        failure: AdapterFailure,
        has_progressed: bool,
    },
    DiskFull,
    /// The store's disk is full, not the download's.
    DataFolderFull,
    NeedsInput,
    /// A checksum mismatch dropped the bytes; the download starts over at once.
    Restart,
    /// The job left the state this task expected, through a command or a
    /// failed verification.
    Gone,
}

impl From<AdapterFailure> for Halt {
    fn from(failure: AdapterFailure) -> Self {
        Self::Failure {
            failure,
            has_progressed: false,
        }
    }
}

pub(crate) async fn run(shared: &Shared, id: JobId, mut stop: watch::Receiver<Option<Stop>>) {
    if let Some(failure) = network_input::refusal_of(shared, id).await {
        return fail(shared, id, failure).await;
    }
    let mut attempt = Attempt::new(shared, id, &mut stop);
    let mut attempts = 0;
    loop {
        let outcome = attempt.run().await;
        attempt.is_quiet_waived = false;
        let Err(halt) = outcome else {
            return;
        };
        let (failure, has_progressed) = match halt {
            Halt::Stopped(_) | Halt::Gone => return,
            Halt::Restart => continue,
            Halt::DiskFull => return disk_full::pause(shared, id).await,
            Halt::DataFolderFull => return disk_full::pause_for_store(shared, id).await,
            Halt::NeedsInput => return settle(shared, id, Event::Pause(PauseReason::InputRequired)).await,
            Halt::Failure {
                failure,
                has_progressed,
            } => (failure, has_progressed),
        };
        if is_offline(&*shared.net_env, &failure) {
            if !wait_for_network(&mut attempt).await {
                return;
            }
            continue;
        }
        attempts = if has_progressed { 1 } else { attempts + 1 };
        let backoff = Backoff::from(&*shared.settings.get());
        let Some(delay) = backoff.delay(&failure, attempts, &*shared.random) else {
            return fail(shared, id, failure).await;
        };
        if !wait(&mut attempt, delay, failure).await {
            return;
        }
    }
}

/// Applies the event that ends this task. Refusal means a command already
/// moved the job on, and that command's state stands.
async fn settle(shared: &Shared, id: JobId, event: Event) {
    let outcome = shared.jobs.apply(id, event, "job actor").await;
    unless_store_full(shared, id, outcome).await;
}

/// Fails the job with `failure`; refusal means a command already moved
/// the job on, and that command's state stands.
async fn fail(shared: &Shared, id: JobId, failure: AdapterFailure) {
    let outcome = record_failure(&shared.jobs, id, failure).await;
    unless_store_full(shared, id, outcome).await;
}

/// So a job never stays Running when the store had no room for its change.
async fn unless_store_full(shared: &Shared, id: JobId, outcome: Result<JobRecord, AppError>) {
    if let Err(AppError::DataFolderFull { .. }) = outcome {
        disk_full::pause_for_store(shared, id).await;
    }
}

/// Fails the job with `failure`, keeping its message and detail for the
/// detail pane.
pub(crate) async fn record_failure(
    jobs: &Jobs,
    id: JobId,
    failure: AdapterFailure,
) -> Result<JobRecord, AppError> {
    let failed = log::failed(&failure);
    let change = Change {
        event: Event::Fatal(failure.kind),
        command: "job actor",
        edit: |job: &mut JobRecord| job.failure = Some(RecordedFailure::of(failure)),
        extra: Vec::new(),
        notes: vec![failed],
    };
    jobs.apply_change(id, change).await
}

/// Spends the time the network is down in `Waiting`, with no retry time
/// since none is known, and without using an attempt; false when the job
/// was stopped or moved on.
async fn wait_for_network(attempt: &mut Attempt<'_>) -> bool {
    let jobs = &attempt.shared.jobs;
    let change = Change {
        event: Event::Stalled,
        command: "network down",
        // A wait for the network waits for no retry, so it keeps no cause.
        edit: |job: &mut JobRecord| job.failure = None,
        extra: Vec::new(),
        notes: vec![LogEvent::Offline],
    };
    if !waits(attempt, jobs.apply_change(attempt.id, change).await).await {
        return false;
    }
    let net_env = &*attempt.shared.net_env;
    tokio::select! {
        biased;
        _ = stopped(attempt.stop) => return false,
        () = until_online(net_env, &*jobs.clock) => {}
    }
    resumed(attempt, "network up").await
}

async fn waits(attempt: &Attempt<'_>, outcome: Result<JobRecord, AppError>) -> bool {
    let is_waiting = outcome.is_ok();
    unless_store_full(attempt.shared, attempt.id, outcome).await;
    is_waiting
}

async fn resumed(attempt: &mut Attempt<'_>, command: &'static str) -> bool {
    match attempt.start_again(Event::WaitEnded, command).await {
        Ok(()) => true,
        Err(Halt::DataFolderFull) => {
            disk_full::pause_for_store(attempt.shared, attempt.id).await;
            false
        }
        Err(_) => false,
    }
}

async fn until_online(net_env: &dyn NetEnvPort, clock: &dyn ClockPort) {
    while !net_env.is_online() {
        clock.sleep(NETWORK_POLL).await;
    }
}

/// Spends `delay` in `Waiting` after `failure`; false when the job was
/// stopped or moved on.
async fn wait(attempt: &mut Attempt<'_>, delay: Duration, failure: AdapterFailure) -> bool {
    let jobs = &attempt.shared.jobs;
    let retry_at = wall_after(&*jobs.clock, delay);
    let cause = RecordedFailure::waited_after(&failure);
    let retrying = LogEvent::Retrying {
        error: failure.kind,
        message: LoggedMessage::cut(failure.message),
        retry_at: retry_at.0,
    };
    let change = Change {
        event: Event::Stalled,
        command: "job actor",
        edit: |job: &mut JobRecord| {
            job.retry_at = Some(retry_at);
            job.failure = Some(cause);
        },
        extra: Vec::new(),
        notes: vec![retrying],
    };
    if !waits(attempt, jobs.apply_change(attempt.id, change).await).await {
        return false;
    }
    tokio::select! {
        biased;
        _ = stopped(attempt.stop) => return false,
        () = jobs.clock.sleep(delay) => {}
    }
    resumed(attempt, "job actor").await
}
