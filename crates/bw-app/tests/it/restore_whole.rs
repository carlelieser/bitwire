use std::sync::Arc;

use crate::support::gated_state::GatedState;
use crate::support::{Fixture, GatedProtocol, Setup, URL, active_job, folder, idle};
use bw_app::{AddJob, AppError, BATCH, Data, Removal};
use bw_core::ids::{JobId, RemovalId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, JobScheduling, JobSource, JobStatus, StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;

#[tokio::test(start_paused = true)]
async fn a_restored_job_is_listed_only_once_its_file_is_back() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;
    let undo = fixture
        .engine
        .remove(id, Data::Delete)
        .await
        .expect("remove")
        .expect("undo");
    fixture.storage.hold_next_restore();
    let engine = fixture.engine.clone();
    let restoring = tokio::spawn(async move { engine.restore(undo).await });
    fixture.storage.restore_held().await;

    assert_eq!(
        fixture.engine.job(id).await,
        Err(AppError::UnknownJob(id)),
        "listed before its file"
    );
    fixture.storage.release_restore();
    let restored = restoring.await.expect("task").expect("restore");
    assert_eq!(restored.files_not_restored, []);
    assert!(fixture.storage.file(&folder().join("file.bin")).is_some());
}

async fn removed_in_two_batches(fixture: &Fixture) -> RemovalId {
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let queue = fixture.engine.default_queue();
    let records = (1..=2 * BATCH as u64).map(|n| JobRecord {
        id: JobId::from_parts(n, u128::from(n)),
        source: JobSource {
            name: format!("file-{n}.bin"),
            ..active_job(queue).source
        },
        scheduling: JobScheduling {
            position: i64::try_from(n).expect("small"),
            ..active_job(queue).scheduling
        },
        status: JobStatus {
            state: paused,
            ..active_job(queue).status
        },
        ..active_job(queue)
    });
    let ids: Vec<JobId> = records.clone().map(|job| job.id).collect();
    fixture
        .state
        .commit(records.map(StateWrite::put_job).collect())
        .await
        .expect("seed");
    let keep = Removal {
        data: Data::Keep,
        expect: None,
    };
    fixture
        .engine
        .remove_jobs(&ids, keep)
        .await
        .expect("remove")
        .undo
        .expect("undo")
}

#[tokio::test(start_paused = true)]
async fn a_stop_waits_for_the_restore_batch_in_hand_and_begins_no_other() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    let undo = removed_in_two_batches(&fixture).await;

    port.hold_next_queues_read();
    let engine = fixture.engine.clone();
    let restoring = tokio::spawn(async move { engine.restore(undo).await });
    port.read_held().await;
    let engine = fixture.engine.clone();
    let stopping = tokio::spawn(async move { engine.stop().await });
    idle().await;
    assert!(!stopping.is_finished(), "the stop did not wait for the batch");
    port.release();
    stopping.await.expect("stop");
    let restored = restoring.await.expect("task").expect("restore");

    assert_eq!((restored.jobs.len(), restored.remaining), (BATCH, BATCH));
    assert_eq!(restored.failure, Some(AppError::Stopping));
}

#[tokio::test(start_paused = true)]
async fn a_restore_waits_for_a_batch_still_moving_its_files() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let mut ids = Vec::new();
    for name in ["one", "two"] {
        let add = AddJob {
            input: Locator::parse(&format!("https://example.com/{name}.bin")).expect("URL"),
            directory: None,
            queue: None,
        };
        let id = fixture.engine.add(add).await.expect("add").id;
        fixture.wait_for_state(id, State::Complete).await;
        ids.push(id);
    }
    let trash = Removal {
        data: Data::Delete,
        expect: None,
    };
    let first = fixture
        .engine
        .remove_jobs(&ids[..1], trash)
        .await
        .expect("remove");
    let undo = first.undo.expect("undo");
    fixture.storage.hold_next_trash();
    let engine = fixture.engine.clone();
    let second = ids[1];
    let adding = tokio::spawn(async move { engine.remove_jobs_into(&[second], trash, Some(undo)).await });
    fixture.storage.trash_held().await;

    let engine = fixture.engine.clone();
    let restoring = tokio::spawn(async move { engine.restore(undo).await });
    idle().await;
    fixture.storage.release_trash();
    adding.await.expect("task").expect("remove into");
    let restored = restoring.await.expect("task").expect("restore");

    assert_eq!((restored.jobs.len(), restored.remaining), (2, 0));
    assert_eq!(restored.failure, None);
}
