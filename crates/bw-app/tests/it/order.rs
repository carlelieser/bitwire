use crate::support;

use crate::support::{Fixture, GatedProtocol, Setup, URL, folder};
use bw_app::{AddJob, AppError, NewQueue, Placement, Settings, Skip, Skipped};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::scheduler::holds_slot;

/// An engine with a paused one-job queue holding four queued jobs.
async fn four_held() -> (Fixture, QueueId, Vec<JobId>) {
    let setup = Setup {
        settings: Settings {
            connections_per_job: 1,
            ..support::settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(0)).await;
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let queue = fixture.engine.create_queue(new).await.expect("queue").id;
    fixture.engine.pause_queue(queue).await.expect("pause");
    let mut ids = Vec::new();
    for index in 0..4 {
        let add = AddJob {
            input: Locator::parse(URL).expect("URL"),
            directory: Some(folder().join(format!("order-{index}"))),
            queue: Some(queue),
        };
        ids.push(fixture.engine.add(add).await.expect("add").id);
    }
    (fixture, queue, ids)
}

async fn order(fixture: &Fixture, queue: QueueId) -> Vec<JobId> {
    let jobs = fixture.engine.jobs().await.expect("jobs");
    jobs.iter()
        .filter(|job| job.queue == queue)
        .map(|job| job.id)
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_queue_starts_its_jobs_in_the_order_they_were_put_in() {
    let (fixture, queue, ids) = four_held().await;
    let engine = &fixture.engine;
    assert_eq!(order(&fixture, queue).await, ids, "added order");

    engine.reorder(&[ids[3]], Placement::Top).await.expect("top");
    engine
        .reorder(&[ids[0]], Placement::Bottom)
        .await
        .expect("bottom");
    engine
        .reorder(&[ids[2]], Placement::Before(ids[1]))
        .await
        .expect("before");
    let expected = vec![ids[3], ids[2], ids[1], ids[0]];
    assert_eq!(order(&fixture, queue).await, expected);

    engine.resume_queue(queue).await.expect("resume");
    fixture.wait_for(ids[3], |job| holds_slot(job.state)).await;
    for id in &expected[1..] {
        assert_eq!(engine.job(*id).await.expect("job").state, State::Queued);
    }
}

#[tokio::test(start_paused = true)]
async fn several_jobs_keep_their_order_among_themselves() {
    let (fixture, queue, ids) = four_held().await;

    let moved = fixture
        .engine
        .reorder(&[ids[3], ids[1]], Placement::Top)
        .await
        .expect("top");

    assert_eq!(
        moved.done.iter().map(|job| job.id).collect::<Vec<_>>(),
        [ids[3], ids[1]]
    );
    let expected = vec![ids[1], ids[3], ids[0], ids[2]];
    assert_eq!(order(&fixture, queue).await, expected, "kept as they stood");
}

#[tokio::test(start_paused = true)]
async fn a_job_moved_to_another_queue_can_go_first_there() {
    let (fixture, held, ids) = four_held().await;
    let default = fixture.engine.default_queue();
    fixture
        .engine
        .move_jobs(&[ids[0], ids[1]], default, Placement::Bottom)
        .await
        .expect("move");

    fixture
        .engine
        .move_jobs(&[ids[3]], default, Placement::Top)
        .await
        .expect("move");

    assert_eq!(order(&fixture, default).await, [ids[3], ids[0], ids[1]]);
    assert_eq!(order(&fixture, held).await, [ids[2]]);
}

#[tokio::test(start_paused = true)]
async fn bad_placements_change_nothing_and_ids_of_no_job_are_skipped() {
    let (fixture, queue, ids) = four_held().await;
    let unknown = JobId::from_parts(1, 1);

    let itself = fixture.engine.reorder(&[ids[0]], Placement::Before(ids[0])).await;
    assert!(matches!(itself, Err(AppError::InvalidInput(_))), "{itself:?}");
    let missing = fixture
        .engine
        .reorder(&[ids[0], unknown], Placement::Top)
        .await
        .expect("the known job moves");
    let gone = Skipped {
        job: unknown,
        reason: Skip::Gone,
    };
    assert_eq!(missing.skipped, [gone], "an id of no job is skipped");
    let nowhere = fixture
        .engine
        .reorder(&[ids[0]], Placement::Before(unknown))
        .await;
    assert!(matches!(nowhere, Err(AppError::UnknownJob(_))), "{nowhere:?}");

    assert_eq!(order(&fixture, queue).await, ids);
}
