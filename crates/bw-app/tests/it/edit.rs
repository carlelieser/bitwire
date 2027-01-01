use std::path::PathBuf;

use crate::support::{BLOCK, Fixture, GatedProtocol, URL, body, folder};
use bw_app::{AddJob, AppError, JobChange, NewQueue};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::JobRecord;
use bw_core::ports::{Preallocate, StoragePort};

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

async fn halfway(fixture: &Fixture, directory: PathBuf) -> JobId {
    let id = add(fixture, directory, None).await;
    fixture.wait_for(id, |job| job.content.completed_bytes >= 2 * BLOCK).await;
    id
}

#[tokio::test(start_paused = true)]
async fn an_active_job_moves_its_partial_file_and_goes_on() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = halfway(&fixture, place("active-before")).await;
    let change = JobChange {
        name: Some("renamed.bin".to_owned()),
        directory: Some(place("active-after")),
        ..JobChange::default()
    };

    let updated = fixture.engine.update_job(id, change).await.expect("update");
    fixture.protocol.release();

    assert_eq!(updated.source.name, "renamed.bin");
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

#[tokio::test(start_paused = true)]
async fn a_name_chosen_before_the_start_wins_over_the_servers() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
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
    assert_eq!(done.source.name, "chosen.bin");
    let file = fixture.storage.file(&place("chosen").join("chosen.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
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
    assert_eq!(job.placement.directory, Some(place("stays")));
    assert!(matches!(
        job.status.state,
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
        .finalize(part, ConflictPolicy::Fail, bw_core::ports::OriginMark::NoLink)
        .await
        .expect("finalize");
}

#[tokio::test(start_paused = true)]
async fn a_queued_job_cannot_take_a_name_a_file_holds() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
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

    let Err(AppError::NameTaken(name)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(name, "taken.bin");
    let job = fixture.engine.job(id).await.expect("job");
    assert_ne!(job.source.name, "taken.bin");
}

#[tokio::test(start_paused = true)]
async fn a_refused_rename_leaves_an_active_job_running() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = halfway(&fixture, place("running")).await;
    finished_file(&fixture, place("running").join("taken.bin")).await;
    let change = JobChange {
        name: Some("taken.bin".to_owned()),
        ..JobChange::default()
    };

    let refused = fixture.engine.update_job(id, change).await;

    assert!(matches!(refused, Err(AppError::NameTaken(_))), "{refused:?}");
    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.status.state, State::Active);
    assert_eq!(job.placement.directory, Some(place("running")));
    fixture.protocol.release();
    fixture.wait_for_state(id, State::Complete).await;
}

async fn held_queue(fixture: &Fixture) -> QueueId {
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let held = fixture.engine.create_queue(new).await.expect("queue").id;
    fixture.engine.pause_queue(held).await.expect("pause");
    held
}

async fn rename(fixture: &Fixture, id: JobId, name: &str) -> Result<JobRecord, AppError> {
    let change = JobChange {
        name: Some(name.to_owned()),
        ..JobChange::default()
    };
    fixture.engine.update_job(id, change).await
}

#[tokio::test(start_paused = true)]
async fn a_queued_jobs_name_is_refused_to_another_job() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let held = held_queue(&fixture).await;
    let first = add(&fixture, place("claimed"), Some(held)).await;
    let second = add(&fixture, place("claimed"), Some(held)).await;
    rename(&fixture, first, "alpha.bin").await.expect("rename");

    let refused = rename(&fixture, second, "alpha.bin").await;

    let Err(AppError::NameTaken(name)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(name, "alpha.bin");
    assert_eq!(
        fixture.engine.job(second).await.expect("job").source.name,
        "file (1).bin"
    );
}

#[tokio::test(start_paused = true)]
async fn an_active_or_paused_jobs_name_is_refused_to_another_job() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let running = halfway(&fixture, place("busy")).await;
    let held = held_queue(&fixture).await;
    let other = add(&fixture, place("busy"), Some(held)).await;
    rename(&fixture, other, "alpha.bin").await.expect("rename");

    let active = rename(&fixture, other, "file.bin").await;
    fixture.engine.pause(running).await.expect("pause");
    let paused = rename(&fixture, other, "file.bin").await;

    assert!(matches!(active, Err(AppError::NameTaken(_))), "{active:?}");
    assert!(matches!(paused, Err(AppError::NameTaken(_))), "{paused:?}");
}

#[tokio::test(start_paused = true)]
async fn a_job_refused_for_a_name_keeps_running() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let running = halfway(&fixture, place("steady")).await;
    let held = held_queue(&fixture).await;
    let other = add(&fixture, place("steady"), Some(held)).await;
    rename(&fixture, other, "alpha.bin").await.expect("rename");

    let refused = rename(&fixture, running, "alpha.bin").await;

    assert!(matches!(refused, Err(AppError::NameTaken(_))), "{refused:?}");
    assert_eq!(
        fixture.engine.job(running).await.expect("job").status.state,
        State::Active
    );
}

#[tokio::test(start_paused = true)]
async fn a_name_is_free_in_another_folder_and_for_its_own_job() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let held = held_queue(&fixture).await;
    let first = add(&fixture, place("here"), Some(held)).await;
    let second = add(&fixture, place("there"), Some(held)).await;
    rename(&fixture, first, "alpha.bin").await.expect("rename");

    let elsewhere = rename(&fixture, second, "alpha.bin").await;
    let own = rename(&fixture, first, "alpha.bin").await;

    assert!(elsewhere.is_ok(), "{elsewhere:?}");
    assert!(own.is_ok(), "{own:?}");
}

#[tokio::test(start_paused = true)]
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
        assert!(
            matches!(refused, Err(AppError::InvalidInput(_) | AppError::Folder(_))),
            "{refused:?}"
        );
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
    let refused = fixture.engine.update_job(id, rename).await.expect_err("refused");
    assert!(matches!(refused, AppError::NotAllowed { .. }), "{refused:?}");
    let reason = format!("job.update does not apply to job {id} while it is complete");
    assert_eq!(refused.to_string(), reason);
}
