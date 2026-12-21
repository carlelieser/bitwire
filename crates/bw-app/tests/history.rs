mod support;

use std::sync::Arc;

use bw_app::{AddJob, Data};
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::{StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;
use support::{Fixture, GatedProtocol, URL};

async fn added(fixture: &Fixture) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

#[tokio::test(start_paused = true)]
async fn a_new_engine_has_had_no_jobs() {
    let fixture = Fixture::start(GatedProtocol::held()).await;

    assert!(!fixture.engine.has_had_jobs().await.expect("history"));
}

#[tokio::test(start_paused = true)]
async fn removing_every_job_still_counts_as_having_had_jobs() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = added(&fixture).await;
    assert!(fixture.engine.has_had_jobs().await.expect("history"));

    fixture.engine.remove(id, Data::Keep).await.expect("remove");

    assert!(fixture.engine.jobs().await.expect("jobs").is_empty());
    assert!(fixture.engine.has_had_jobs().await.expect("history"));
}

#[tokio::test(start_paused = true)]
async fn a_cleared_history_survives_a_restart() {
    let state = Arc::new(MemoryState::default());
    let first = Fixture::start_on(Arc::clone(&state), GatedProtocol::held()).await;
    let id = added(&first).await;
    first.engine.remove(id, Data::Keep).await.expect("remove");
    first.engine.stop().await;

    let restarted = Fixture::start_on(state, GatedProtocol::held()).await;

    assert!(restarted.engine.has_had_jobs().await.expect("history"));
}

#[tokio::test(start_paused = true)]
async fn a_store_with_jobs_from_before_the_mark_counts_as_started() {
    let state = Arc::new(MemoryState::default());
    let first = Fixture::start_on(Arc::clone(&state), GatedProtocol::held()).await;
    added(&first).await;
    first.engine.stop().await;
    let unmark = StateWrite::DeleteSetting("history.started".to_owned());
    state.commit(vec![unmark]).await.expect("unmark");

    let restarted = Fixture::start_on(state, GatedProtocol::held()).await;

    assert!(restarted.engine.has_had_jobs().await.expect("history"));
}
