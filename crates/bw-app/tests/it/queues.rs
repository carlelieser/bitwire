use crate::support;

use std::path::PathBuf;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, folder, idle};
use bw_app::{AddJob, AppError, NewQueue, Placement, QueueChange, Settings, Skip, Skipped};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{DomainEvent, JobRecord};
use bw_core::scheduler::holds_slot;

/// One connection per job, so a gated job stops after its first block.
async fn start(protocol: GatedProtocol) -> Fixture {
    let setup = Setup {
        settings: Settings {
            connections_per_job: 1,
            ..support::settings()
        },
        ..Setup::default()
    };
    Fixture::start_with(setup, protocol).await
}

fn new_queue(name: &str, max_active: u16) -> NewQueue {
    NewQueue {
        name: name.to_owned(),
        max_active,
        directory: None,
        download_limit: None,
    }
}

/// Adds the `index`th job to `queue`, in a folder of its own.
async fn add(fixture: &Fixture, queue: QueueId, index: usize) -> JobRecord {
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: Some(folder().join(index.to_string())),
        queue: Some(queue),
    };
    fixture.engine.add(add).await.expect("add")
}

async fn states(fixture: &Fixture, ids: &[JobId]) -> Vec<State> {
    let mut states = Vec::new();
    for id in ids {
        states.push(fixture.engine.job(*id).await.expect("job").state);
    }
    states
}

fn is_held_by_queue(job: &JobRecord) -> bool {
    matches!(
        job.state,
        State::Paused {
            reason: PauseReason::Queue,
            ..
        }
    )
}

#[tokio::test(start_paused = true)]
async fn a_queue_runs_at_most_its_limit_in_the_order_jobs_were_added() {
    let fixture = start(GatedProtocol::gated_at(BLOCK)).await;
    let queue = fixture
        .engine
        .create_queue(new_queue("Two at a time", 2))
        .await
        .expect("create");
    let mut ids = Vec::new();
    for index in 0..5 {
        ids.push(add(&fixture, queue.id, index).await.id);
    }

    for id in &ids[..2] {
        fixture.wait_for(*id, |job| job.completed_bytes == BLOCK).await;
    }
    let held = states(&fixture, &ids).await;
    let running: Vec<bool> = held.iter().map(|state| holds_slot(*state)).collect();
    assert_eq!(running, [true, true, false, false, false], "{held:?}");

    fixture.protocol.release();
    for id in &ids {
        fixture.wait_for_state(*id, State::Complete).await;
    }
}

#[tokio::test(start_paused = true)]
async fn queues_list_default_first_and_refuse_bad_values() {
    let fixture = start(GatedProtocol::open()).await;
    let created = fixture
        .engine
        .create_queue(new_queue("  Nightly ", 2))
        .await
        .expect("create");
    assert_eq!(created.name, "Nightly");

    let renamed = QueueChange {
        name: Some("Evening".to_owned()),
        max_active: Some(4),
        ..QueueChange::default()
    };
    let updated = fixture
        .engine
        .update_queue(created.id, renamed)
        .await
        .expect("update");
    assert_eq!((updated.name.as_str(), updated.max_active), ("Evening", 4));
    let queues = fixture.engine.queues().await.expect("queues");
    let ids: Vec<QueueId> = queues.iter().map(|queue| queue.id).collect();
    assert_eq!(ids, [fixture.engine.default_queue(), created.id]);

    let refused = [
        new_queue("evening", 1),
        new_queue(" ", 1),
        new_queue("Wide", 33),
        NewQueue {
            directory: Some(PathBuf::from("relative")),
            download_limit: None,
            ..new_queue("Elsewhere", 1)
        },
    ];
    for queue in refused {
        let result = fixture.engine.create_queue(queue.clone()).await;
        assert!(
            matches!(result, Err(AppError::InvalidInput(_) | AppError::Folder(_))),
            "{queue:?} gave {result:?}"
        );
    }
    assert_eq!(fixture.engine.queues().await.expect("queues").len(), 2);
}

#[tokio::test(start_paused = true)]
async fn pausing_a_queue_pauses_its_jobs_and_resuming_restarts_only_those() {
    let fixture = start(GatedProtocol::gated_at(BLOCK)).await;
    let queue = fixture
        .engine
        .create_queue(new_queue("Held", 1))
        .await
        .expect("create");
    let running = add(&fixture, queue.id, 0).await;
    let waiting = add(&fixture, queue.id, 1).await;
    let mine = add(&fixture, queue.id, 2).await;
    fixture.engine.pause(mine.id).await.expect("pause");
    fixture
        .wait_for(running.id, |job| job.completed_bytes == BLOCK)
        .await;

    let paused = fixture.engine.pause_queue(queue.id).await.expect("pause queue");
    assert!(paused.is_paused);
    for id in [running.id, waiting.id] {
        fixture.wait_for(id, is_held_by_queue).await;
    }
    let late = add(&fixture, queue.id, 3).await;
    fixture.protocol.release();
    fixture.engine.resume_queue(queue.id).await.expect("resume queue");

    for id in [running.id, waiting.id, late.id] {
        fixture.wait_for_state(id, State::Complete).await;
    }
    let user_paused = fixture.engine.job(mine.id).await.expect("job").state;
    assert!(matches!(
        user_paused,
        State::Paused {
            reason: PauseReason::User,
            ..
        }
    ));
}

fn is_paused_by(job: &JobRecord, expected: PauseReason) -> bool {
    matches!(job.state, State::Paused { reason, .. } if reason == expected)
}

#[tokio::test(start_paused = true)]
async fn a_job_the_user_pauses_in_a_paused_queue_stays_paused_when_the_queue_resumes() {
    let fixture = start(GatedProtocol::gated_at(BLOCK)).await;
    let queue = fixture
        .engine
        .create_queue(new_queue("Held", 1))
        .await
        .expect("create");
    let job = add(&fixture, queue.id, 0).await;
    fixture.engine.pause_queue(queue.id).await.expect("pause queue");
    fixture.wait_for(job.id, is_held_by_queue).await;

    fixture.engine.pause(job.id).await.expect("pause");
    fixture.engine.resume_queue(queue.id).await.expect("resume queue");
    idle().await;

    let state = fixture.engine.job(job.id).await.expect("job");
    assert!(is_paused_by(&state, PauseReason::User), "{:?}", state.state);
}

#[tokio::test(start_paused = true)]
async fn a_queue_pause_leaves_a_job_the_user_paused_paused_when_the_queue_resumes() {
    let fixture = start(GatedProtocol::gated_at(BLOCK)).await;
    let queue = fixture
        .engine
        .create_queue(new_queue("Held", 1))
        .await
        .expect("create");
    let job = add(&fixture, queue.id, 0).await;
    fixture.engine.pause(job.id).await.expect("pause");

    fixture.engine.pause_queue(queue.id).await.expect("pause queue");
    fixture.engine.resume_queue(queue.id).await.expect("resume queue");
    idle().await;

    let state = fixture.engine.job(job.id).await.expect("job");
    assert!(is_paused_by(&state, PauseReason::User), "{:?}", state.state);
}

#[tokio::test(start_paused = true)]
async fn removing_a_queue_moves_its_jobs_to_the_default_queue() {
    let fixture = start(GatedProtocol::open()).await;
    let queue = fixture
        .engine
        .create_queue(new_queue("Gone", 1))
        .await
        .expect("create");
    fixture.engine.pause_queue(queue.id).await.expect("pause");
    let job = add(&fixture, queue.id, 0).await;

    fixture.engine.remove_queue(queue.id).await.expect("remove");

    let moved = fixture.engine.job(job.id).await.expect("job");
    assert_eq!(moved.queue, fixture.engine.default_queue());
    assert!(
        fixture
            .events
            .events()
            .contains(&DomainEvent::QueueRemoved { queue: queue.id })
    );
    let default = fixture.engine.remove_queue(fixture.engine.default_queue()).await;
    assert!(matches!(default, Err(AppError::InvalidInput(_))));
    let missing = fixture.engine.remove_queue(queue.id).await;
    assert!(matches!(missing, Err(AppError::UnknownQueue(_))));
}

#[tokio::test(start_paused = true)]
async fn a_job_moved_out_of_a_paused_queue_starts() {
    let fixture = start(GatedProtocol::open()).await;
    let queue = fixture
        .engine
        .create_queue(new_queue("Later", 1))
        .await
        .expect("create");
    fixture.engine.pause_queue(queue.id).await.expect("pause");
    let job = add(&fixture, queue.id, 0).await;

    let unknown = JobId::from_parts(9, 9);
    let default = fixture.engine.default_queue();
    let moved = fixture
        .engine
        .move_jobs(&[job.id, unknown], default, Placement::Bottom)
        .await
        .expect("move");
    let gone = Skipped {
        job: unknown,
        reason: Skip::Gone,
    };
    assert_eq!(moved.skipped, [gone], "an id of no job is skipped");
    fixture.wait_for_state(job.id, State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn a_job_without_a_folder_goes_to_its_queues_folder() {
    let fixture = start(GatedProtocol::open()).await;
    let nightly = folder().join("nightly");
    let new = NewQueue {
        directory: Some(nightly.clone()),
        download_limit: None,
        ..new_queue("Nightly", 1)
    };
    let queue = fixture.engine.create_queue(new).await.expect("create");

    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: Some(queue.id),
    };
    let job = fixture.engine.add(add).await.expect("add");
    fixture.wait_for_state(job.id, State::Complete).await;

    assert!(fixture.storage.file(&nightly.join("file.bin")).is_some());
}
