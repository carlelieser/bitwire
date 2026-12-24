//! A failure's reason a server or the system gave is cut as the engine
//! stores it, the cut recorded on the job and in its log entry.

use crate::support::{Fixture, GatedProtocol, URL};
use bw_app::AddJob;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::log::LogEvent;
use bw_core::ports::{AdapterFailure, Retry, StatePort};
use bw_core::text_bounds::{JobText, MAX_MESSAGE_BYTES};

#[tokio::test(start_paused = true)]
async fn a_reason_past_its_bound_is_stored_cut_and_said_to_be() {
    let protocol = GatedProtocol::open();
    let reason = "é".repeat(MAX_MESSAGE_BYTES);
    protocol.fail_next_open(AdapterFailure::new(
        JobErrorKind::LinkExpired,
        Retry::Fatal,
        reason,
    ));
    let fixture = Fixture::start(protocol).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;

    let stored = fixture.state.job(id).await.expect("readable").expect("present");
    let logged = fixture.logged(id).await;

    let message = stored.error_message.as_deref().expect("a reason");
    assert_eq!(message.len(), MAX_MESSAGE_BYTES);
    assert_eq!(stored.truncated, [JobText::ErrorMessage]);
    let failed = logged
        .iter()
        .find(|event| matches!(event, LogEvent::Failed { .. }));
    let Some(LogEvent::Failed {
        message: Some(text),
        is_truncated,
        ..
    }) = failed
    else {
        panic!("{logged:?}");
    };
    assert_eq!((text.len(), *is_truncated), (MAX_MESSAGE_BYTES, true));
}

#[tokio::test(start_paused = true)]
async fn a_retried_failures_reason_past_its_bound_is_logged_cut() {
    let protocol = GatedProtocol::open();
    let reason = "é".repeat(MAX_MESSAGE_BYTES);
    protocol.fail_next_open(AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        reason,
    ));
    let fixture = Fixture::start(protocol).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;

    let logged = fixture.logged(id).await;

    let retrying = logged
        .iter()
        .find(|event| matches!(event, LogEvent::Retrying { .. }));
    let Some(LogEvent::Retrying {
        message,
        is_truncated,
        ..
    }) = retrying
    else {
        panic!("{logged:?}");
    };
    assert_eq!((message.len(), *is_truncated), (MAX_MESSAGE_BYTES, true));
}
