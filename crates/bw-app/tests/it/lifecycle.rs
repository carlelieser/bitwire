use crate::support;

use std::sync::Arc;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder, idle};
use bw_app::{AddJob, Settings};
use bw_core::ids::JobId;
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::scheduler::holds_slot;
use bw_testkit::fakes::{MemoryState, MemoryStorage};

fn one_connection(state: Arc<MemoryState>, storage: Arc<MemoryStorage>) -> Setup {
    Setup {
        state,
        storage,
        settings: Settings {
            connections_per_job: 1,
            ..support::settings()
        },
        ..Setup::default()
    }
}

async fn add(fixture: &Fixture, name: &str) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: Some(folder().join("lifecycle").join(name)),
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

fn reason(state: State) -> Option<PauseReason> {
    match state {
        State::Paused { reason, .. } => Some(reason),
        _ => None,
    }
}

#[tokio::test(start_paused = true)]
async fn pausing_all_holds_every_unfinished_job_and_resuming_all_releases_only_those() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let running = add(&fixture, "running").await;
    let mine = add(&fixture, "mine").await;
    fixture.engine.pause(mine).await.expect("pause");
    fixture.wait_for(running, |job| holds_slot(job.status.state)).await;

    let paused = fixture.engine.pause_all().await.expect("pause all");

    assert_eq!(
        paused.done.iter().map(|job| job.id).collect::<Vec<_>>(),
        [running]
    );
    assert!(paused.skipped.is_empty());
    let job = fixture.engine.job(running).await.expect("job");
    assert_eq!(reason(job.status.state), Some(PauseReason::All));
    fixture.protocol.release();

    let resumed = fixture.engine.resume_all().await.expect("resume all");

    assert_eq!(resumed.iter().map(|job| job.id).collect::<Vec<_>>(), [running]);
    fixture.wait_for_state(running, State::Complete).await;
    let job = fixture.engine.job(mine).await.expect("job");
    assert_eq!(
        reason(job.status.state),
        Some(PauseReason::User),
        "a job the user paused stayed paused"
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_the_user_pauses_after_pause_all_stays_paused_when_all_resume() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = add(&fixture, "after").await;
    fixture.wait_for(id, |job| holds_slot(job.status.state)).await;
    fixture.engine.pause_all().await.expect("pause all");
    fixture
        .wait_for(id, |job| reason(job.status.state) == Some(PauseReason::All))
        .await;

    fixture.engine.pause(id).await.expect("pause");
    fixture.engine.resume_all().await.expect("resume all");
    idle().await;

    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(reason(job.status.state), Some(PauseReason::User));
}

#[tokio::test(start_paused = true)]
async fn pause_all_leaves_a_job_the_user_paused_paused_when_all_resume() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = add(&fixture, "before").await;
    fixture.engine.pause(id).await.expect("pause");

    fixture.engine.pause_all().await.expect("pause all");
    fixture.engine.resume_all().await.expect("resume all");
    idle().await;

    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(reason(job.status.state), Some(PauseReason::User));
}

#[tokio::test(start_paused = true)]
async fn a_user_pause_that_replaced_pause_all_survives_a_restart() {
    let (state, storage) = (
        Arc::new(MemoryState::default()),
        Arc::new(MemoryStorage::default()),
    );
    let first = Fixture::start_with(
        one_connection(Arc::clone(&state), Arc::clone(&storage)),
        GatedProtocol::gated_at(2 * BLOCK),
    )
    .await;
    let id = add(&first, "restart").await;
    first.wait_for(id, |job| holds_slot(job.status.state)).await;
    first.engine.pause_all().await.expect("pause all");
    first.engine.pause(id).await.expect("pause");
    first.engine.stop().await;
    drop(first);

    let second = Fixture::start_with(one_connection(state, storage), GatedProtocol::open()).await;
    second.engine.resume_all().await.expect("resume all");
    idle().await;

    let job = second.engine.job(id).await.expect("job");
    assert_eq!(reason(job.status.state), Some(PauseReason::User));
}

#[tokio::test(start_paused = true)]
async fn a_stopped_engine_starts_nothing_and_the_next_one_goes_on_where_it_stopped() {
    let (state, storage) = (
        Arc::new(MemoryState::default()),
        Arc::new(MemoryStorage::default()),
    );
    let first = Fixture::start_with(
        one_connection(Arc::clone(&state), Arc::clone(&storage)),
        GatedProtocol::gated_at(2 * BLOCK),
    )
    .await;
    let id = add(&first, "stopped").await;
    first.wait_for(id, |job| job.content.completed_bytes >= 2 * BLOCK).await;

    first.engine.stop().await;
    let late = add(&first, "late").await;
    idle().await;

    assert_eq!(first.engine.job(late).await.expect("job").status.state, State::Queued);
    drop(first);
    let second = Fixture::start_with(one_connection(state, storage), GatedProtocol::open()).await;
    second.wait_for_state(id, State::Complete).await;
    let resumed_at = second.protocol.opens().first().expect("an open").start;
    assert_eq!(resumed_at, 2 * BLOCK, "progress was lost");
    let file = second.storage.file(&folder().join("lifecycle/stopped/file.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
}
