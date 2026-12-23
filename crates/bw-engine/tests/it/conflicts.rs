//! Conflict policies over real files: what finalize does to a file that
//! already has the job's name (FEATURES F-4.2). The file is written before
//! the job is added, so no order is left to chance.

mod support;

use bw_app::{AddJob, Data, Settings};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::path::ConflictPolicy;
use support::{Download, PATH, until};

const THEIRS: &[u8] = b"someone else's file";

/// An engine under `conflict`, with someone else's file at the job's name.
async fn over_their_file(conflict: ConflictPolicy) -> Download {
    let download = Download::start(|settings| Settings { conflict, ..settings }).await;
    std::fs::write(download.folder.path().join("data.bin"), THEIRS).expect("write their file");
    download
}

async fn add(download: &Download) -> JobId {
    let job = AddJob {
        input: download.locator(PATH),
        directory: None,
        queue: None,
    };
    download.engine.add(job).await.expect("add").id
}

async fn settled(download: &Download, id: JobId) -> State {
    until(|| async { download.state(id).await.is_terminal() }).await;
    download.state(id).await
}

fn file_exists() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::FileExists,
        failed_step: None,
    })
}

fn read(download: &Download, name: &str) -> Vec<u8> {
    std::fs::read(download.folder.path().join(name)).expect("read file")
}

#[tokio::test(flavor = "multi_thread")]
async fn overwrite_moves_the_file_to_the_trash_and_takes_its_name() {
    let download = over_their_file(ConflictPolicy::Overwrite).await;

    let id = add(&download).await;

    assert_eq!(settled(&download, id).await, State::Complete);
    assert_eq!(read(&download, "data.bin"), download.body);
    let trashed = std::fs::read(download.trash.path().join("data.bin")).expect("trashed");
    assert_eq!(trashed, THEIRS);
}

#[tokio::test(flavor = "multi_thread")]
async fn skip_leaves_the_file_and_fetches_nothing() {
    let download = over_their_file(ConflictPolicy::Skip).await;

    let id = add(&download).await;

    assert_eq!(settled(&download, id).await, file_exists());
    assert_eq!(read(&download, "data.bin"), THEIRS);
    assert_eq!(
        download.ranges_asked(),
        [Some("bytes=0-0".to_owned())],
        "only the probe"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn fail_leaves_the_file_fetches_nothing_and_a_retry_downloads_once_the_name_is_free() {
    let download = over_their_file(ConflictPolicy::Fail).await;
    let id = add(&download).await;
    assert_eq!(settled(&download, id).await, file_exists());
    assert_eq!(read(&download, "data.bin"), THEIRS);
    assert_eq!(
        download.ranges_asked(),
        [Some("bytes=0-0".to_owned())],
        "only the probe"
    );
    std::fs::remove_file(download.folder.path().join("data.bin")).expect("remove their file");

    download.engine.retry(id, false).await.expect("retry");

    assert_eq!(settled(&download, id).await, State::Complete);
    assert_eq!(read(&download, "data.bin"), download.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_job_stopped_by_a_file_with_its_data_leaves_that_file() {
    let download = over_their_file(ConflictPolicy::Fail).await;
    let id = add(&download).await;
    assert_eq!(settled(&download, id).await, file_exists());

    download.engine.remove(id, Data::Delete).await.expect("remove");

    assert_eq!(read(&download, "data.bin"), THEIRS);
}
