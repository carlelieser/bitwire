//! Idle exit waits out every kind of work the engine does without a
//! client: the grace counts from the moment the last of it ends.

use std::sync::Arc;

use crate::support::gated_state::GatedState;
use crate::support::idle::{GRACE, IdleWait, add_of, idle_settings};
use crate::support::{BLOCK, Fixture, GatedProtocol, Setup};
use bw_app::{NewQueue, QueueChange, Settings};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::ports::{AdapterFailure, Retry, StateWrite};
use bw_testkit::fakes::MemoryState;
use tokio::time::{Instant, sleep};

const FIRST: &str = "https://example.com/files/first.bin";
const SECOND: &str = "https://example.com/files/second.bin";

async fn engine_on(protocol: GatedProtocol, settings: Settings) -> Fixture {
    let setup = Setup {
        settings,
        ..Setup::default()
    };
    Fixture::start_with(setup, protocol).await
}

async fn add(fixture: &Fixture, url: &str) -> JobId {
    fixture.engine.add(add_of(url)).await.expect("add").id
}

/// The wait ends exactly one grace after `id` completes.
async fn ends_a_grace_after(fixture: &Fixture, id: JobId, wait: IdleWait) {
    fixture.wait_for_state(id, State::Complete).await;
    let completed = Instant::now();

    assert_eq!(wait.ended_at().await - completed, GRACE);
}

#[tokio::test(start_paused = true)]
async fn an_active_job_holds_it() {
    let fixture = engine_on(GatedProtocol::gated_at(BLOCK), idle_settings()).await;
    let id = add(&fixture, FIRST).await;
    fixture.wait_for_state(id, State::Active).await;
    let wait = IdleWait::start(&fixture.engine, 0);

    sleep(GRACE * 3).await;
    fixture.protocol.release();

    ends_a_grace_after(&fixture, id, wait).await;
}

#[tokio::test(start_paused = true)]
async fn a_queued_job_holds_it_until_it_has_run() {
    let fixture = engine_on(GatedProtocol::gated_at(BLOCK), idle_settings()).await;
    let one_slot = QueueChange {
        max_active: Some(1),
        ..QueueChange::default()
    };
    let queue = fixture.engine.default_queue();
    fixture
        .engine
        .update_queue(queue, one_slot)
        .await
        .expect("one slot");
    let first = add(&fixture, FIRST).await;
    let second = add(&fixture, SECOND).await;
    fixture.wait_for_state(first, State::Active).await;
    let wait = IdleWait::start(&fixture.engine, 0);

    sleep(GRACE * 3).await;
    fixture.protocol.release();

    fixture.wait_for_state(first, State::Complete).await;
    ends_a_grace_after(&fixture, second, wait).await;
}

#[tokio::test(start_paused = true)]
async fn a_job_waiting_to_retry_holds_it() {
    let protocol = GatedProtocol::open();
    let busy = Retry::TransientAfter(GRACE * 3);
    protocol.fail_next_open(AdapterFailure::new(JobErrorKind::HttpStatus, busy, "HTTP 503"));
    let fixture = engine_on(protocol, idle_settings()).await;
    let id = add(&fixture, FIRST).await;
    fixture.wait_for_state(id, State::Waiting).await;

    let wait = IdleWait::start(&fixture.engine, 0);

    ends_a_grace_after(&fixture, id, wait).await;
}

#[tokio::test(start_paused = true)]
async fn a_job_waiting_for_the_network_holds_it() {
    let protocol = GatedProtocol::open();
    let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "unreachable");
    protocol.fail_next_open(failure);
    let fixture = engine_on(protocol, idle_settings()).await;
    fixture.net_env.set_online(false);
    let id = add(&fixture, FIRST).await;
    fixture.wait_for_state(id, State::Waiting).await;
    let wait = IdleWait::start(&fixture.engine, 0);

    sleep(GRACE * 3).await;
    fixture.net_env.set_online(true);

    ends_a_grace_after(&fixture, id, wait).await;
}

#[tokio::test(start_paused = true)]
async fn a_paused_job_and_a_job_in_a_paused_queue_are_not_work() {
    let fixture = engine_on(GatedProtocol::gated_at(BLOCK), idle_settings()).await;
    let paused_job = add(&fixture, FIRST).await;
    fixture.engine.pause(paused_job).await.expect("pause");
    let new_queue = NewQueue {
        name: "Later".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let queue = fixture.engine.create_queue(new_queue).await.expect("queue");
    fixture.engine.pause_queue(queue.id).await.expect("pause queue");
    let held = bw_app::AddJob {
        queue: Some(queue.id),
        ..add_of(SECOND)
    };
    fixture.engine.add(held).await.expect("add to the paused queue");
    let start = Instant::now();

    let ended = IdleWait::start(&fixture.engine, 0).ended_at().await;

    assert_eq!(ended - start, GRACE);
}

/// The first job completes and the second, next in its one-slot queue,
/// never gets the slot: nothing runs, yet the second is still work.
#[tokio::test(start_paused = true)]
async fn the_gap_between_a_job_ending_and_the_next_starting_holds_it() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        settings: idle_settings(),
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::gated_at(BLOCK), port.clone()).await;
    let one_slot = QueueChange {
        max_active: Some(1),
        ..QueueChange::default()
    };
    let queue = fixture.engine.default_queue();
    fixture
        .engine
        .update_queue(queue, one_slot)
        .await
        .expect("one slot");
    let first = add(&fixture, FIRST).await;
    let second = add(&fixture, SECOND).await;
    port.refuse_batches_with(move |write| {
        matches!(write, StateWrite::PutJob(job) if job.id == second && job.state == State::Starting)
    });
    let mut wait = IdleWait::start(&fixture.engine, 0);

    fixture.protocol.release();
    fixture.wait_for_state(first, State::Complete).await;

    assert!(
        wait.is_still_waiting().await,
        "exited with a job queued for a free slot"
    );
    let left = fixture.engine.job(second).await.expect("second job");
    assert_eq!(left.state, State::Queued);
}
