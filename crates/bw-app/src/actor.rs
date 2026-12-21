//! The task that runs one job while it holds a queue slot: attempts,
//! backoff between them, and the job's final state (ARCHITECTURE §7.1).

use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::job::{Event, PauseReason};
use bw_core::ports::{AdapterFailure, JobRecord};
use bw_core::time::Timestamp;
use tokio::sync::watch;

use crate::disk_full;
use crate::engine::Shared;
use crate::jobs::Change;
use crate::retry::Backoff;
use crate::transfer::{Attempt, stopped};

/// A command that ends a running job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Pause,
    Remove,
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
    NeedsInput,
    /// The job left the state this task expected, through a command.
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
    let mut attempt = Attempt {
        shared,
        id,
        stop: &mut stop,
    };
    let mut attempts = 0;
    loop {
        let Err(halt) = attempt.run().await else {
            return;
        };
        let (failure, has_progressed) = match halt {
            Halt::Stopped(_) | Halt::Gone => return,
            Halt::DiskFull => return disk_full::pause(shared, id).await,
            Halt::NeedsInput => return settle(shared, id, Event::Pause(PauseReason::InputRequired)).await,
            Halt::Failure {
                failure,
                has_progressed,
            } => (failure, has_progressed),
        };
        attempts = if has_progressed { 1 } else { attempts + 1 };
        let backoff = Backoff::from(&*shared.settings.get());
        let Some(delay) = backoff.delay(&failure, attempts) else {
            return fail(shared, id, failure).await;
        };
        if !wait(&mut attempt, delay).await {
            return;
        }
    }
}

/// Applies the event that ends this task. Refusal means a command already
/// moved the job on, and that command's state stands.
async fn settle(shared: &Shared, id: JobId, event: Event) {
    let outcome = shared.jobs.apply(id, event, "job actor").await;
    drop(outcome);
}

/// Fails the job with `failure`, keeping its message for the detail pane.
async fn fail(shared: &Shared, id: JobId, failure: AdapterFailure) {
    let change = Change {
        event: Event::Fatal(failure.kind),
        command: "job actor",
        edit: |job: &mut JobRecord| job.error_message = Some(failure.message),
        extra: Vec::new(),
    };
    drop(shared.jobs.apply_change(id, change).await);
}

/// Whole seconds, rounded up, so the wire time is never before the real one.
fn ceil_seconds(delay: Duration) -> i64 {
    let whole = i64::try_from(delay.as_secs()).unwrap_or(i64::MAX);
    whole.saturating_add(i64::from(delay.subsec_nanos() > 0))
}

/// Spends `delay` in `Waiting`; false when the job was stopped or moved on.
async fn wait(attempt: &mut Attempt<'_>, delay: Duration) -> bool {
    let jobs = &attempt.shared.jobs;
    let retry_at = Timestamp(jobs.clock.wall().0.saturating_add(ceil_seconds(delay)));
    let change = Change {
        event: Event::Stalled,
        command: "job actor",
        edit: |job: &mut JobRecord| job.retry_at = Some(retry_at),
        extra: Vec::new(),
    };
    if jobs.apply_change(attempt.id, change).await.is_err() {
        return false;
    }
    tokio::select! {
        biased;
        _ = stopped(attempt.stop) => return false,
        () = jobs.clock.sleep(delay) => {}
    }
    jobs.apply(attempt.id, Event::WaitEnded, "job actor")
        .await
        .is_ok()
}
