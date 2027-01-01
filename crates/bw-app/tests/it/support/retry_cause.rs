use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Settings};
use bw_core::api::job::{JobErrorView, JobView};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::log::LogEvent;
use bw_core::ports::{AdapterFailure, DomainEvent, FailureDetail, JobRecord, Retry};
use bw_testkit::fakes::MemoryState;

use super::{Fixture, GatedProtocol, Setup, URL};

pub const MINUTE: Duration = Duration::from_secs(60);
pub const NOT_SET: &str = "request to example.com failed: the manual proxy has no host or port";

pub type Cause = (Option<JobErrorKind>, Option<FailureDetail>, Option<String>);

/// Retries that wait up to a minute, so a test acts while one waits.
pub fn minute_waits() -> Settings {
    Settings {
        retry_base: MINUTE,
        retry_cap: MINUTE,
        ..super::settings()
    }
}

pub async fn start(state: &Arc<MemoryState>, protocol: GatedProtocol) -> Fixture {
    let setup = Setup {
        state: Arc::clone(state),
        settings: minute_waits(),
        ..Setup::default()
    };
    Fixture::start_with(setup, protocol).await
}

pub fn proxy_not_set() -> AdapterFailure {
    AdapterFailure::new(JobErrorKind::Network, Retry::Transient, NOT_SET)
        .with_detail(FailureDetail::ProxyNotSet)
}

pub fn busy() -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::HttpStatus,
        Retry::TransientAfter(MINUTE),
        "HTTP 503",
    )
}

pub async fn add(fixture: &Fixture) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

pub fn cause(job: &JobRecord) -> Cause {
    let message = job.failure_message().map(|message| message.as_str().to_owned());
    (job.retry_kind(), job.failure_detail(), message)
}

pub fn not_set_cause() -> Cause {
    (
        Some(JobErrorKind::Network),
        Some(FailureDetail::ProxyNotSet),
        Some(NOT_SET.to_owned()),
    )
}

pub fn not_set_view() -> JobErrorView {
    JobErrorView {
        kind: "network".to_owned(),
        message: Some(NOT_SET.to_owned()),
        detail: Some(FailureDetail::ProxyNotSet),
        challenge: None,
        http_status: None,
    }
}

pub fn last_error(job: &JobRecord) -> Option<JobErrorView> {
    JobView::new(job, |_| true).last_error
}

fn retry_waits(logged: &[LogEvent]) -> usize {
    let waits = logged
        .iter()
        .filter(|event| matches!(event, LogEvent::Retrying { .. }));
    waits.count()
}

/// The wait's state and its log entry are stored together, so the log
/// entry shows the state is stored.
pub async fn after_waits(fixture: &Fixture, id: JobId, count: usize) -> JobRecord {
    let look = async || {
        let job = fixture.engine.job(id).await.expect("job");
        let waits = retry_waits(&fixture.logged(id).await);
        if waits >= count && job.status.state == State::Waiting {
            Ok(job)
        } else {
            Err(format!("{waits} waits: {job:?}"))
        }
    };
    fixture.watch().until("the retry wait", look).await
}

pub fn told(fixture: &Fixture, id: JobId) -> Vec<(State, Option<JobErrorView>)> {
    let changes = fixture
        .events
        .events()
        .into_iter()
        .filter_map(|event| match event {
            DomainEvent::JobState {
                job,
                current,
                last_error,
                ..
            } if job == id => Some((current, last_error.map(|cause| *cause))),
            _ => None,
        });
    changes.collect()
}
