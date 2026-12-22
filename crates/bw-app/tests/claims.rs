mod support;

use bw_app::{AddJob, AppError, JobChange, NewQueue};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::path::TargetPath;
use bw_core::ports::{AdapterFailure, Retry, StoragePort};
use support::{BLOCK, Fixture, GatedProtocol, URL, folder};

async fn add(fixture: &Fixture, queue: Option<bw_core::ids::QueueId>) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue,
    };
    fixture.engine.add(add).await.expect("add").id
}

/// A queued job in the default folder, renamed away from the shared name.
async fn renamed_aside(fixture: &Fixture) -> JobId {
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let held = fixture.engine.create_queue(new).await.expect("queue").id;
    fixture.engine.pause_queue(held).await.expect("pause");
    let id = add(fixture, Some(held)).await;
    rename(fixture, id, "alpha.bin").await.expect("rename");
    id
}

async fn rename(fixture: &Fixture, id: JobId, name: &str) -> Result<(), AppError> {
    let change = JobChange {
        name: Some(name.to_owned()),
        ..JobChange::default()
    };
    fixture.engine.update_job(id, change).await.map(|_| ())
}

#[tokio::test(start_paused = true)]
async fn a_completed_jobs_name_is_free_once_its_file_is_gone() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let done = add(&fixture, None).await;
    fixture.wait_for_state(done, State::Complete).await;
    let file = TargetPath::new(folder().join("file.bin")).expect("absolute");
    let storage: &dyn StoragePort = &*fixture.storage;
    storage.trash(&file).await.expect("trash");
    let waiting = renamed_aside(&fixture).await;

    let renamed = rename(&fixture, waiting, "file.bin").await;

    assert!(renamed.is_ok(), "{renamed:?}");
}

#[tokio::test(start_paused = true)]
async fn a_failed_jobs_name_is_refused_to_another_job() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let failed = add(&fixture, None).await;
    fixture
        .wait_for(failed, |job| job.completed_bytes >= 2 * BLOCK)
        .await;
    fixture.engine.pause(failed).await.expect("pause");
    let expired = AdapterFailure::new(JobErrorKind::LinkExpired, Retry::Fatal, "403");
    fixture.protocol.fail_next_open(expired);
    fixture.engine.resume(failed).await.expect("resume");
    fixture
        .wait_for(failed, |job| matches!(job.state, State::Failed(_)))
        .await;
    let waiting = renamed_aside(&fixture).await;

    let refused = rename(&fixture, waiting, "file.bin").await;

    assert!(matches!(refused, Err(AppError::NameTaken(_))), "{refused:?}");
}
