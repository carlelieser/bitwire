//! A connection's failure goes out with the next checkpoint, so a transfer
//! never waits on the log.

use bw_core::ids::JobId;
use bw_core::job::{Event, State};
use bw_core::locator::Locator;
use bw_core::log::{JobLog, LogEntry, LogEvent, LoggedMessage, LoggedOrigin, origin};
use bw_core::ports::{AdapterFailure, JobRecord, StateWrite};
use bw_core::time::Timestamp;

use crate::{AppError, Engine};

/// Its texts are within their bounds by their type.
pub(crate) fn note(job: JobId, at: Timestamp, event: LogEvent) -> StateWrite {
    StateWrite::AppendLog {
        job,
        entry: LogEntry { at, event },
    }
}

pub(crate) fn redirected(target: &Locator) -> Option<LogEvent> {
    let Locator::Url(url) = target else {
        return None;
    };
    Some(LogEvent::Redirected {
        to: LoggedOrigin::cut(origin(url)),
    })
}

pub(crate) fn failed(failure: &AdapterFailure) -> LogEvent {
    LogEvent::Failed {
        error: failure.kind,
        message: Some(LoggedMessage::cut(failure.message.clone())),
        storage: failure.storage.clone(),
        detail: failure.detail,
    }
}

/// `Stalled` and `Fatal` log nothing: their callers note why the job waits
/// or what it failed with.
pub(crate) fn transition(event: Event, previous: State, job: &JobRecord) -> Option<LogEvent> {
    match (event, job.status.state) {
        (Event::SlotGranted, _) => Some(LogEvent::Started),
        (Event::ProbeSucceeded, _) => Some(LogEvent::Downloading {
            total_bytes: job.content.total_bytes,
            has_ranges: job.content.has_ranges.unwrap_or(false),
        }),
        (Event::BytesComplete, _) if !job.content.checksums.is_empty() => Some(LogEvent::Verifying),
        (Event::Verified, _) => verified(job),
        (Event::StepsSucceeded, State::Complete) => Some(LogEvent::Completed),
        (Event::Fatal(_), _) => None,
        (_, State::Failed(failure)) if !previous.is_terminal() => Some(LogEvent::Failed {
            error: failure.kind,
            message: job.failure_message().cloned().map(LoggedMessage),
            storage: None,
            detail: job.failure_detail(),
        }),
        (Event::Pause(_), State::Paused { reason, .. }) if previous != job.status.state => {
            Some(LogEvent::Paused { reason })
        }
        (Event::Resume(_), _) => Some(LogEvent::Resumed),
        (Event::Retry, _) => Some(LogEvent::Retried),
        (Event::RefreshSource, _) => Some(LogEvent::LinkUpdated),
        _ => None,
    }
}

fn verified(job: &JobRecord) -> Option<LogEvent> {
    let algorithms: Vec<String> = job
        .content
        .checksums
        .iter()
        .filter(|checksum| checksum.actual.is_some() && !checksum.is_mismatch())
        .map(|checksum| checksum.algorithm.to_string())
        .collect();
    (!algorithms.is_empty()).then_some(LogEvent::Verified { algorithms })
}

impl Engine {
    /// Read together so the job and its log agree.
    pub async fn job_and_log(&self, id: JobId, after: Option<u64>) -> Result<(JobRecord, JobLog), AppError> {
        self.core.shared.jobs.with_log(id, after).await
    }
}
