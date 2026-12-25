//! `lastError`: the failure a job waits to retry, present exactly while it
//! waits for a retry, never in place of `error` (#680).

use crate::support::records::record;
use bw_core::api::job::{JobErrorView, JobView};
use bw_core::bounded::Message;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::ports::{FailureDetail, JobRecord, RecordedFailure};
use bw_core::time::Timestamp;
use serde_json::json;

const NOT_SET: &str = "the manual proxy has no host or port";

/// A job in `state` holding a `proxy_not_set` failure, with `kind` as the
/// kind of the one it waits to retry and `retry_at` as given.
fn holding(state: State, retry_at: Option<Timestamp>, kind: Option<JobErrorKind>) -> JobRecord {
    JobRecord {
        failure: Some(RecordedFailure {
            detail: Some(FailureDetail::ProxyNotSet),
            retry_kind: kind,
            ..RecordedFailure::said(Message::cut(NOT_SET))
        }),
        retry_at,
        ..record(state)
    }
}

fn wire(job: &JobRecord) -> serde_json::Value {
    serde_json::to_value(JobView::new(job, |_| true)).expect("serializes")
}

#[test]
fn a_job_waiting_to_retry_shows_the_failure_it_waits_after_as_last_error() {
    let job = holding(State::Waiting, Some(Timestamp(90)), Some(JobErrorKind::Network));

    let shown = wire(&job);

    let expected = json!({ "kind": "network", "message": NOT_SET, "detail": "proxy_not_set" });
    assert_eq!(shown["lastError"], expected);
    assert!(shown.get("error").is_none(), "{shown}");
    assert_eq!(JobErrorView::retried(&job), serde_json::from_value(expected).ok());
}

#[test]
fn last_error_is_present_exactly_when_the_job_waits_for_a_retry_after_a_failure() {
    let network = Some(JobErrorKind::Network);
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let cases = [
        (
            "waiting for a retry",
            holding(State::Waiting, Some(Timestamp(90)), network),
            true,
        ),
        (
            "waiting for the network",
            holding(State::Waiting, None, network),
            false,
        ),
        (
            "a wait stored before the kind was kept",
            holding(State::Waiting, Some(Timestamp(90)), None),
            false,
        ),
        (
            "the retried attempt",
            holding(State::Active, None, network),
            false,
        ),
        (
            "queued again at a restart",
            holding(State::Queued, None, network),
            false,
        ),
        ("failed", holding(failed, None, None), false),
    ];

    for (case, job, is_shown) in cases {
        let shown = wire(&job);

        assert_eq!(shown.get("lastError").is_some(), is_shown, "{case}: {shown}");
    }
}
