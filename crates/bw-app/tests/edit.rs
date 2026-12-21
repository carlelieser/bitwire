mod support;

use std::path::PathBuf;

use bw_app::{AddJob, AppError, JobChange, NewQueue};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Preallocate, StoragePort};
use support::{BLOCK, Fixture, GatedProtocol, URL, body, folder};

fn place(name: &str) -> PathBuf {
    folder().join("edit").join(name)
}

async fn add(fixture: &Fixture, directory: PathBuf, queue: Option<QueueId>) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: Some(directory),
        queue,
    };
    fixture.engine.add(add).await.expect("add").id
}

/// A job held at the gate with two blocks written.
async fn halfway(fixture: &Fixture, directory: PathBuf) -> JobId {
    let id = add(fixture, directory, None).await;
    fixture.wait_for(id, |job| job.completed_bytes >= 2 * BLOCK).await;
    id
}

#[tokio::test]
async fn an_active_job_moves_its_partial_file_and_goes_on() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = halfway(&fixture, place("active-before")).await;
    let change = JobChange {
        name: Some("renamed.bin".to_owned()),
        directory: Some(place("active-after")),
        queue: None,
    };

    let updated = fixture.engine.update_job(id, change).await.expect("update");
    fixture.protocol.release();

    assert_eq!(updated.name, "renamed.bin");
    fixture.wait_for_state(id, State::Complete).await;
    let file = fixture.storage.file(&place("active-after").join("renamed.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
    assert_eq!(
        fixture.storage.file(&place("active-before").join("file.bin")),
        None
    );
    let resumed_at = fixture.protocol.opens().last().expect("an open").start;
    assert_eq!(resumed_at, 2 * BLOCK, "progress was lost");
}

#[tokio::test]
async fn a_name_chosen_before_the_start_wins_over_the_servers() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
    };
    let held = fixture.engine.create_queue(new).await.expect("queue").id;
    fixture.engine.pause_queue(held).await.expect("pause");
    let id = add(&fixture, place("chosen"), Some(held)).await;
    let change = JobChange {
        name: Some("chosen.bin".to_owned()),
        queue: Some(fixture.engine.default_queue()),
        ..JobChange::default()
    };

    fixture.engine.update_job(id, change).await.expect("update");

    let done = fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(done.name, "chosen.bin");
    let file = fixture.storage.file(&place("chosen").join("chosen.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
}

#[tokio::test]
async fn a_job_whose_file_cannot_move_stays_where_it_was() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = halfway(&fixture, place("stays")).await;
    let taken = TargetPath::new(place("taken").join("file.bin")).expect("absolute");
    let storage: &dyn StoragePort = &*fixture.storage;
    let part = storage
        .prepare(&taken, None, Preallocate::None)
        .await
        .expect("prepare");
    storage.close(part).await.expect("close");
    let change = JobChange {
        directory: Some(place("taken")),
        ..JobChange::default()
    };

    let refused = fixture.engine.update_job(id, change).await;

    assert!(matches!(refused, Err(AppError::Storage(_))), "{refused:?}");
    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.directory, Some(place("stays")));
    assert!(matches!(
        job.state,
        State::Paused {
            reason: PauseReason::User,
            ..
        }
    ));
}

async fn finished_file(fixture: &Fixture, path: PathBuf) {
    let taken = TargetPath::new(path).expect("absolute");
    let storage: &dyn StoragePort = &*fixture.storage;
    let part = storage
        .prepare(&taken, None, Preallocate::None)
        .await
        .expect("prepare");
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
}

#[tokio::test]
async fn a_queued_job_cannot_take_a_name_a_file_holds() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
    };
    let held = fixture.engine.create_queue(new).await.expect("queue").id;
    fixture.engine.pause_queue(held).await.expect("pause");
    let id = add(&fixture, place("queued"), Some(held)).await;
    finished_file(&fixture, place("queued").join("taken.bin")).await;
    let change = JobChange {
        name: Some("taken.bin".to_owned()),
        ..JobChange::default()
    };

    let refused = fixture.engine.update_job(id, change).await;

    let Err(AppError::InvalidInput(reason)) = refused else {
        panic!("{refused:?}");
    };
    assert!(reason.contains("taken.bin"), "{reason}");
    let job = fixture.engine.job(id).await.expect("job");
    assert_ne!(job.name, "taken.bin");
}

#[tokio::test]
async fn a_refused_rename_leaves_an_active_job_running() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = halfway(&fixture, place("running")).await;
    finished_file(&fixture, place("running").join("taken.bin")).await;
    let change = JobChange {
        name: Some("taken.bin".to_owned()),
        ..JobChange::default()
    };

    let refused = fixture.engine.update_job(id, change).await;

    assert!(matches!(refused, Err(AppError::InvalidInput(_))), "{refused:?}");
    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.state, State::Active);
    assert_eq!(job.directory, Some(place("running")));
    fixture.protocol.release();
    fixture.wait_for_state(id, State::Complete).await;
}

#[tokio::test]
async fn bad_changes_are_refused() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let id = add(&fixture, place("bad"), None).await;
    let cases = [
        JobChange {
            name: Some("a/b.bin".to_owned()),
            ..JobChange::default()
        },
        JobChange {
            directory: Some(PathBuf::from("relative")),
            ..JobChange::default()
        },
    ];
    for change in cases {
        let refused = fixture.engine.update_job(id, change).await;
        assert!(matches!(refused, Err(AppError::InvalidInput(_))), "{refused:?}");
    }
    let nowhere = JobChange {
        queue: Some(QueueId::from_parts(1, 1)),
        ..JobChange::default()
    };
    let refused = fixture.engine.update_job(id, nowhere).await;
    assert!(matches!(refused, Err(AppError::UnknownQueue(_))), "{refused:?}");

    fixture.wait_for_state(id, State::Complete).await;
    let rename = JobChange {
        name: Some("late.bin".to_owned()),
        ..JobChange::default()
    };
    let refused = fixture.engine.update_job(id, rename).await;
    assert!(matches!(refused, Err(AppError::NotAllowed { .. })), "{refused:?}");
}
