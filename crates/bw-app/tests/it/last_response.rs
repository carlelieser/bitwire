//! A job's last response (ARCHITECTURE §5): each probe stores what the
//! server answered, a later one replaces it, the job record and job lists
//! never carry it, removing the job deletes it and Undo brings it back,
//! a new link or a moved login clears it, and one that no longer decodes
//! reads as absent.

mod support;

use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Data, Settings};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, JobMatch, JobOrder, JobQuery, Retry, StatePort, StateWrite};
use bw_core::response::ProbeResponse;
use bw_testkit::fakes::MemoryState;
use support::faulty_state::FaultyState;
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL, settings};

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

fn answer(status: u16) -> ProbeResponse {
    ProbeResponse::capture(status, [("content-type", &b"application/octet-stream"[..])])
}

/// A job whose first probe was answered with 206, held at the gate.
async fn probed() -> (Fixture, JobId) {
    let protocol = GatedProtocol::gated_at(BLOCK);
    protocol.answer_with(answer(206));
    let fixture = Fixture::start(protocol).await;
    let job = fixture.engine.add(add()).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes == BLOCK).await;
    (fixture, job.id)
}

#[tokio::test(start_paused = true)]
async fn a_probe_stores_its_response_and_the_next_replaces_it() {
    let (fixture, id) = probed().await;
    assert_eq!(
        fixture.engine.last_response(id).await.expect("read"),
        Some(answer(206))
    );

    fixture.engine.pause(id).await.expect("pause");
    fixture.protocol.answer_with(answer(200));
    fixture.protocol.release();
    fixture.engine.resume(id).await.expect("resume");
    fixture.wait_for_state(id, State::Complete).await;

    assert_eq!(
        fixture.engine.last_response(id).await.expect("read"),
        Some(answer(200))
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_never_probed_has_no_response() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let queue = fixture.engine.queues().await.expect("queues")[0].id;
    fixture.engine.pause_queue(queue).await.expect("pause");
    let job = fixture.engine.add(add()).await.expect("add");

    assert_eq!(fixture.engine.last_response(job.id).await.expect("read"), None);
}

#[tokio::test(start_paused = true)]
async fn removing_a_job_deletes_its_response_and_undo_brings_it_back() {
    let setup = Setup {
        settings: Settings {
            undo_window: Duration::from_secs(60),
            ..settings()
        },
        ..Setup::default()
    };
    let protocol = GatedProtocol::open();
    protocol.answer_with(answer(206));
    let fixture = Fixture::start_with(setup, protocol).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;
    let engine = &fixture.engine;

    let removed = engine.remove(id, Data::KeepFinished).await.expect("remove");
    let removal = engine
        .keep_for_undo(vec![removed.expect("can be undone")])
        .expect("kept");
    assert_eq!(fixture.state.last_response(id).await.expect("read"), None);

    engine.restore(removal).await.expect("restore");
    assert_eq!(engine.last_response(id).await.expect("read"), Some(answer(206)));
}

#[tokio::test(start_paused = true)]
async fn job_reads_do_not_load_the_response_and_a_corrupt_one_reads_as_absent() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::corrupting_last_responses(Arc::clone(&state)));
    let setup = Setup {
        state: Arc::clone(&state),
        ..Setup::default()
    };
    let protocol = GatedProtocol::open();
    protocol.answer_with(answer(206));
    let fixture = Fixture::start_over(setup, protocol, port).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;

    assert_eq!(fixture.engine.jobs().await.expect("list").len(), 1);
    let found = fixture.engine.list_jobs(&everything()).await.expect("list");
    assert_eq!(found.items.len(), 1);
    assert_eq!(fixture.engine.last_response(id).await.expect("read"), None);
}

fn everything() -> JobQuery {
    JobQuery {
        filter: JobMatch::default(),
        order: JobOrder::default(),
        after: None,
        limit: 100,
    }
}

#[tokio::test(start_paused = true)]
async fn a_new_link_clears_the_response_of_the_old_one() {
    let (fixture, id) = probed().await;
    let engine = &fixture.engine;
    engine.pause(id).await.expect("pause");
    fixture.protocol.fail_next_open(AdapterFailure::new(
        JobErrorKind::LinkExpired,
        Retry::Fatal,
        "403",
    ));
    engine.resume(id).await.expect("resume");
    fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;
    assert!(engine.last_response(id).await.expect("read").is_some());
    let queue = engine.default_queue();
    engine.pause_queue(queue).await.expect("pause the queue");

    let fresh = Locator::parse("https://mirror.example.com/files/file.bin").expect("URL");
    engine.refresh_source(id, fresh).await.expect("refresh");

    assert_eq!(engine.last_response(id).await.expect("read"), None);
}

#[tokio::test(start_paused = true)]
async fn a_login_moved_out_of_the_link_clears_the_response() {
    let first = Fixture::start(GatedProtocol::held()).await;
    let queue = first.engine.default_queue();
    first.engine.pause_queue(queue).await.expect("pause the queue");
    let id = first.engine.add(add()).await.expect("add").id;
    first.engine.stop().await;
    let mut stored = first.state.job(id).await.expect("read").expect("stored");
    stored.input = Locator::parse("https://ann:pa55@example.com/files/file.bin").expect("URL");
    let writes = vec![
        StateWrite::put_job(stored),
        StateWrite::PutLastResponse {
            job: id,
            response: answer(206),
        },
    ];
    first.state.commit(writes).await.expect("seed");

    let again = Fixture::start_on(Arc::clone(&first.state), GatedProtocol::held()).await;
    again.wait_for(id, |job| !job.input.has_login()).await;

    assert_eq!(again.engine.last_response(id).await.expect("read"), None);
}

/// The probe of a resumed `probed()` job fails with `failure`.
async fn failing_probe(failure: AdapterFailure) -> (Fixture, JobId) {
    let (fixture, id) = probed().await;
    fixture.engine.pause(id).await.expect("pause");
    fixture.protocol.fail_next_probe(failure);
    fixture.engine.resume(id).await.expect("resume");
    fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;
    (fixture, id)
}

#[tokio::test(start_paused = true)]
async fn a_probe_that_fails_stores_the_response_that_failed_it() {
    let refused =
        AdapterFailure::new(JobErrorKind::LinkExpired, Retry::Fatal, "403").with_response(answer(403));

    let (fixture, id) = failing_probe(refused).await;

    assert_eq!(
        fixture.engine.last_response(id).await.expect("read"),
        Some(answer(403))
    );
}

#[tokio::test(start_paused = true)]
async fn a_probe_that_gets_no_response_clears_the_stored_one() {
    let unreachable = AdapterFailure::new(JobErrorKind::Network, Retry::Fatal, "no route");

    let (fixture, id) = failing_probe(unreachable).await;

    assert_eq!(fixture.engine.last_response(id).await.expect("read"), None);
}

#[tokio::test(start_paused = true)]
async fn a_probe_that_reports_no_response_clears_the_stored_one() {
    let (fixture, id) = probed().await;
    fixture.engine.pause(id).await.expect("pause");
    fixture.protocol.answer_without_response();
    fixture.protocol.release();
    fixture.engine.resume(id).await.expect("resume");
    fixture.wait_for_state(id, State::Complete).await;

    assert_eq!(fixture.engine.last_response(id).await.expect("read"), None);
}
