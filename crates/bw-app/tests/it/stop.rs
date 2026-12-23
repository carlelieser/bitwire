//! A clean stop logs each job it leaves running as stopped, so the next
//! start queues them again without calling them interrupted; it bounds
//! every wait of a batch on the engine's clock (ARCHITECTURE §2), and a
//! second stop returns only with the first.

use std::sync::Arc;
use std::time::Duration;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, idle};
use bw_app::{AddJob, AppError, Data, Removal};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::log::{LogEvent, LogLevel};
use bw_testkit::fakes::MemoryState;

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_running_at_a_clean_stop_is_logged_as_stopped_not_interrupted() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(state.clone(), GatedProtocol::gated_at(BLOCK)).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for(id, |job| job.completed_bytes >= BLOCK).await;

    fixture.engine.stop().await;
    let again = Setup {
        state,
        storage: fixture.storage.clone(),
        ..Setup::default()
    };
    let restarted = Fixture::start_with(again, GatedProtocol::open()).await;
    restarted.wait_for_state(id, State::Complete).await;

    let logged = restarted.logged(id).await;
    assert!(logged.contains(&LogEvent::Stopped), "{logged:?}");
    assert!(!logged.contains(&LogEvent::Interrupted), "{logged:?}");
    assert_eq!(LogEvent::Stopped.level(), LogLevel::Info);
}

#[tokio::test(start_paused = true)]
async fn a_stop_waits_for_a_file_coming_back_from_the_trash_only_till_its_bound() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;
    let trash = Removal {
        data: Data::Delete,
        expect: None,
    };
    let removed = fixture.engine.remove_jobs(&[id], trash).await.expect("remove");
    let undo = removed.undo.expect("undo");
    fixture.storage.hold_next_restore();
    let engine = fixture.engine.clone();
    let restoring = tokio::spawn(async move { engine.restore(undo).await });
    fixture.storage.restore_held().await;

    let engine = fixture.engine.clone();
    let stopping = tokio::spawn(async move { engine.stop().await });
    idle().await;
    assert!(!stopping.is_finished(), "the stop did not wait at all");
    tokio::time::advance(Duration::from_secs(3)).await;
    let stopped = tokio::time::timeout(Duration::from_secs(60), stopping).await;
    stopped.expect("the stop went on after its bound").expect("stop");

    let restored = restoring.await.expect("task");
    assert!(matches!(restored, Err(AppError::Stopping)), "{restored:?}");
    assert_eq!(
        fixture.engine.jobs().await.expect("jobs"),
        [],
        "no job came back unsure of its file"
    );
}

#[tokio::test(start_paused = true)]
async fn a_second_stop_returns_only_once_the_first_has_stopped_every_transfer() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Active).await;
    fixture.storage.hold_next_finalize();
    fixture.protocol.release();
    fixture.storage.finalize_held().await;

    let (first, second) = (fixture.engine.clone(), fixture.engine.clone());
    let first = tokio::spawn(async move { first.stop().await });
    idle().await;
    let second = tokio::spawn(async move { second.stop().await });
    idle().await;
    assert!(
        !second.is_finished(),
        "the second stop returned while a transfer ran"
    );
    fixture.storage.release_finalize();
    first.await.expect("first stop");
    second.await.expect("second stop");
}
