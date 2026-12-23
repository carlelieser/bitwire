//! A job a removal leaves on the list (ARCHITECTURE §9.2) goes on exactly
//! as it was: a refused commit stops nothing, so a waiting job keeps its
//! retry and a running one keeps running, with no change of state.

use std::time::Duration;

use crate::support::gated_state::GatedState;
use crate::support::{Fixture, GatedProtocol, Setup, URL, idle, settings};
use bw_app::{AddJob, AppError, JobChange, Removal, Settings};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, DomainEvent, Retry, StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;
use std::sync::Arc;

async fn refusing_removal(protocol: GatedProtocol) -> (Fixture, JobId) {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        settings: Settings {
            retry_base: Duration::from_secs(60),
            retry_cap: Duration::from_secs(60),
            ..settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, protocol, port.clone()).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    port.refuse_batches_with(move |write| matches!(write, StateWrite::DeleteJob(job) if *job == id));
    (fixture, id)
}

/// The states `id` entered, in order.
fn states_of(fixture: &Fixture, id: JobId) -> Vec<State> {
    let events = fixture.events.events();
    let entered = events.iter().filter_map(|event| match event {
        DomainEvent::JobState { job, current, .. } if *job == id => Some(*current),
        _ => None,
    });
    entered.collect()
}

#[tokio::test(start_paused = true)]
async fn a_waiting_job_a_refused_removal_leaves_keeps_its_retry() {
    let protocol = GatedProtocol::open();
    let busy = AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Transient, "HTTP 503");
    protocol.fail_next_open(busy);
    let (fixture, id) = refusing_removal(protocol).await;
    let waiting = fixture.wait_for_state(id, State::Waiting).await;
    let before = states_of(&fixture, id);

    let refused = fixture.engine.remove_jobs(&[id], Removal::default()).await;
    idle().await;

    assert!(matches!(refused, Err(AppError::State(_))), "{refused:?}");
    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!((job.state, job.retry_at), (State::Waiting, waiting.retry_at));
    assert_eq!(states_of(&fixture, id), before, "no change of state");
    tokio::time::advance(Duration::from_secs(61)).await;
    fixture.wait_for_state(id, State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn a_running_job_a_refused_removal_leaves_runs_on() {
    let (fixture, id) = refusing_removal(GatedProtocol::held()).await;
    fixture.wait_for_state(id, State::Active).await;
    let before = states_of(&fixture, id).len();

    let refused = fixture.engine.remove_jobs(&[id], Removal::default()).await;
    fixture.protocol.release();
    fixture.wait_for_state(id, State::Complete).await;

    assert!(matches!(refused, Err(AppError::State(_))), "{refused:?}");
    let after = &states_of(&fixture, id)[before..];
    assert!(!after.contains(&State::Starting), "it started over: {after:?}");
}

#[tokio::test(start_paused = true)]
async fn an_update_to_a_job_being_removed_changes_nothing() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::held(), port.clone()).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    let before = fixture.wait_for_state(id, State::Active).await;
    let engine = fixture.engine.clone();
    port.hold_next_read_of(id);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[id], Removal::default()).await });
    port.read_held().await;

    let change = JobChange {
        name: Some("renamed.bin".to_owned()),
        ..JobChange::default()
    };
    let updated = fixture.engine.update_job(id, change).await;
    // Refused before it looks at what it is given (§9.2's order).
    let unknown = JobChange {
        category: Some(Some("no such category".to_owned())),
        ..JobChange::default()
    };
    let checked = fixture.engine.update_job(id, unknown).await;
    let job = fixture.state.job(id).await.expect("read").expect("still listed");
    port.release();
    removing.await.expect("task").expect("remove");

    assert!(matches!(updated, Err(AppError::NotAllowed { .. })), "{updated:?}");
    assert!(matches!(checked, Err(AppError::NotAllowed { .. })), "{checked:?}");
    assert_eq!((job.state, job.name), (State::Active, before.name));
}
