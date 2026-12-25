//! The other ways a waiting job's cause goes on or goes (#680): a wait for
//! the network keeps none, a host's quiet period during the retried
//! attempt keeps it, a restart carries it into the requeued attempt, and
//! a restored removal comes back without it. Time is paused.

use std::sync::Arc;

use crate::support::GatedProtocol;
use crate::support::quiet_host::{self, SAME_HOST};
use crate::support::retry_cause::{
    MINUTE, add, after_waits, cause, last_error, not_set_cause, not_set_view, proxy_not_set, start,
};
use bw_app::Data;
use bw_core::job::{JobErrorKind, State};
use bw_core::log::LogEvent;
use bw_core::ports::{AdapterFailure, Retry};
use bw_testkit::fakes::MemoryState;

#[tokio::test(start_paused = true)]
async fn a_wait_for_the_network_during_the_retried_attempt_keeps_no_cause() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    protocol.fail_next_probe(AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        "reset",
    ));
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;
    let waiting = after_waits(&fixture, id, 1).await;
    fixture.net_env.set_online(false);

    let offline = fixture
        .wait_for(id, |job| job.state == State::Waiting && job.retry_at.is_none())
        .await;

    assert_eq!(cause(&waiting), not_set_cause());
    assert_eq!(cause(&offline), (None, None, None));
    assert_eq!(last_error(&offline), None);
}

#[tokio::test(start_paused = true)]
async fn a_hosts_quiet_period_during_the_retried_attempt_keeps_the_cause() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;
    let waiting = after_waits(&fixture, id, 1).await;
    // Another job's reply quiets the host for longer than the first job waits.
    let quieting = AdapterFailure::new(
        JobErrorKind::HttpStatus,
        Retry::TransientAfter(2 * MINUTE),
        "HTTP 503",
    );
    fixture.protocol.fail_next_probe(quieting);
    quiet_host::add(&fixture, SAME_HOST).await;

    let held = fixture
        .watch()
        .until("the retried attempt held back", async || {
            let logged = fixture.logged(id).await;
            let job = fixture.engine.job(id).await.expect("job");
            let is_held = logged
                .iter()
                .any(|event| matches!(event, LogEvent::HostBusy { .. }));
            if is_held && job.state == State::Waiting {
                Ok(job)
            } else {
                Err(format!("{job:?}"))
            }
        })
        .await;

    assert_eq!(cause(&waiting), not_set_cause());
    assert!(held.retry_at.is_some(), "{held:?}");
    assert_eq!(cause(&held), not_set_cause());
    assert_eq!(last_error(&held), Some(not_set_view()));
}

#[tokio::test(start_paused = true)]
async fn a_restart_carries_the_cause_into_the_requeued_attempt_until_its_outcome() {
    let state = Arc::new(MemoryState::default());
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    let first = start(&state, protocol).await;
    let id = add(&first).await;
    let waiting = after_waits(&first, id, 1).await;
    first.engine.stop().await;
    drop(first);

    let second = start(&state, GatedProtocol::held()).await;
    let requeued = second.wait_for_state(id, State::Active).await;
    second.protocol.release();
    let complete = second.wait_for_state(id, State::Complete).await;

    assert_eq!(cause(&waiting), not_set_cause());
    assert_eq!(cause(&requeued), not_set_cause());
    assert_eq!(last_error(&requeued), None);
    assert_eq!(cause(&complete), (None, None, None));
}

#[tokio::test(start_paused = true)]
async fn a_restored_waiting_job_comes_back_queued_without_its_cause() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;
    let waiting = after_waits(&fixture, id, 1).await;
    let removal = fixture.engine.remove(id, Data::Keep).await.expect("remove");

    let restored = fixture
        .engine
        .restore(removal.expect("undoable"))
        .await
        .expect("restore");

    assert_eq!(cause(&waiting), not_set_cause());
    let back = &restored.jobs[0];
    assert_eq!(back.state, State::Queued);
    assert_eq!(cause(back), (None, None, None));
}
