mod support;

use std::sync::Arc;

use bw_app::AddJob;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;
use support::{BLOCK, Fixture, GatedProtocol, PausedClock, Setup, URL};

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_counts_the_time_it_runs_and_not_the_time_it_is_paused() {
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let setup = Setup {
        clock: clock.clone(),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await;
    let job = fixture.engine.add(add()).await.expect("add");
    let running = fixture.wait_for(job.id, |job| job.completed_bytes == BLOCK).await;
    assert_eq!(running.started_at, Some(Timestamp(1_000)));

    clock.set_wall(1_030);
    let paused = fixture.engine.pause(job.id).await.expect("pause");
    clock.set_wall(1_500);
    fixture.engine.resume(job.id).await.expect("resume");
    fixture.wait_for(job.id, |job| job.started_at.is_some()).await;
    clock.set_wall(1_510);
    fixture.protocol.release();
    let done = fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!((paused.elapsed_seconds, paused.started_at), (30, None));
    assert_eq!((done.elapsed_seconds, done.started_at), (40, None));
}

#[tokio::test(start_paused = true)]
async fn re_downloading_starts_the_elapsed_time_over() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(state.clone(), GatedProtocol::open()).await;
    let job = fixture.engine.add(add()).await.expect("add");
    let failed = JobRecord {
        state: State::Failed(Failure {
            kind: JobErrorKind::ChecksumMismatch,
            failed_step: None,
        }),
        elapsed_seconds: 90,
        ..fixture.wait_for_state(job.id, State::Complete).await
    };
    state
        .commit(vec![StateWrite::put_job(failed)])
        .await
        .expect("store failure");

    let retried = fixture.engine.retry(job.id, true).await.expect("retry");

    assert_eq!(retried.elapsed_seconds, 0);
}
