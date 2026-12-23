//! What a job's log records (FEATURES F-5.1 "Detail pane", Log). A state
//! change is logged in the batch that stores it; why a job waits is logged
//! by the code that knows, and a connection's failure goes out with the
//! next checkpoint, so a transfer never waits on the log.

use bw_core::ids::JobId;
use bw_core::job::{Event, State};
use bw_core::locator::Locator;
use bw_core::log::{JobLog, LogEntry, LogEvent, origin};
use bw_core::ports::{AdapterFailure, JobRecord, StateWrite};
use bw_core::text_bounds::JobText;
use bw_core::time::Timestamp;

use crate::{AppError, Engine};

/// The write that logs `event` for `job` at `at`, its text within its bound.
pub(crate) fn note(job: JobId, at: Timestamp, event: LogEvent) -> StateWrite {
    let event = event.bounded();
    StateWrite::AppendLog {
        job,
        entry: LogEntry { at, event },
    }
}

/// The entry of a probe that was redirected to `target`.
pub(crate) fn redirected(target: &Locator) -> Option<LogEvent> {
    let Locator::Url(url) = target else {
        return None;
    };
    Some(LogEvent::Redirected {
        to: origin(url),
        is_truncated: false,
    })
}

/// The entry of a job failing with `failure`.
pub(crate) fn failed(failure: &AdapterFailure) -> LogEvent {
    LogEvent::Failed {
        error: failure.kind,
        message: Some(failure.message.clone()),
        storage: failure.storage.clone(),
        detail: failure.detail,
        is_truncated: false,
    }
}

/// What `event` moving `job` on from `previous` logs, if anything.
/// `Stalled` and `Fatal` log nothing: their callers note why the job waits
/// or what it failed with.
pub(crate) fn transition(event: Event, previous: State, job: &JobRecord) -> Option<LogEvent> {
    match (event, job.state) {
        (Event::SlotGranted, _) => Some(LogEvent::Started),
        (Event::ProbeSucceeded, _) => Some(LogEvent::Downloading {
            total_bytes: job.total_bytes,
            has_ranges: job.has_ranges.unwrap_or(false),
        }),
        (Event::BytesComplete, _) if !job.checksums.is_empty() => Some(LogEvent::Verifying),
        (Event::Verified, _) => verified(job),
        (Event::StepsSucceeded, State::Complete) => Some(LogEvent::Completed),
        (Event::Fatal(_), _) => None,
        (_, State::Failed(failure)) if !previous.is_terminal() => Some(LogEvent::Failed {
            error: failure.kind,
            message: job.error_message.clone(),
            is_truncated: job.truncated.contains(&JobText::ErrorMessage),
            storage: None,
            detail: job.error_detail,
        }),
        (Event::Pause(_), State::Paused { reason, .. }) if previous != job.state => {
            Some(LogEvent::Paused { reason })
        }
        (Event::Resume(_), _) => Some(LogEvent::Resumed),
        (Event::Retry, _) => Some(LogEvent::Retried),
        (Event::RefreshSource, _) => Some(LogEvent::LinkUpdated),
        _ => None,
    }
}

/// The algorithms the file matched; nothing when it had no checksum to match.
fn verified(job: &JobRecord) -> Option<LogEvent> {
    let algorithms: Vec<String> = job
        .checksums
        .iter()
        .filter(|checksum| checksum.actual.is_some() && !checksum.is_mismatch())
        .map(|checksum| checksum.algorithm.to_string())
        .collect();
    (!algorithms.is_empty()).then_some(LogEvent::Verified { algorithms })
}

impl Engine {
    /// The job with its log, oldest first and with `after` only newer
    /// entries, read together so they agree.
    pub async fn job_and_log(&self, id: JobId, after: Option<u64>) -> Result<(JobRecord, JobLog), AppError> {
        self.core.shared.jobs.with_log(id, after).await
    }
}
