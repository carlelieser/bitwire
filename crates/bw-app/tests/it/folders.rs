//! Where `job.add` puts a job's file (FEATURES, "Folder resolution"): the
//! folder chosen for it, else its queue's, else `storage.default_dir`, and
//! a name the server suggests later leaves that folder as it is.

mod support;

use std::path::PathBuf;

use bw_app::{AddJob, NewQueue};
use bw_core::ids::QueueId;
use bw_core::job::State;
use bw_core::locator::Locator;
use support::{Fixture, GatedProtocol, URL, folder};

async fn queue_with_folder(fixture: &Fixture, directory: Option<PathBuf>) -> QueueId {
    let new = NewQueue {
        name: "Nightly".to_owned(),
        max_active: 1,
        directory,
        download_limit: None,
    };
    fixture.engine.create_queue(new).await.expect("queue").id
}

fn add_to(directory: Option<PathBuf>, queue: Option<QueueId>) -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory,
        queue,
    }
}

#[tokio::test(start_paused = true)]
async fn a_chosen_folder_wins_over_the_queues() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let queue = queue_with_folder(&fixture, Some(folder().join("nightly"))).await;
    let chosen = folder().join("elsewhere");

    let job = fixture
        .engine
        .add(add_to(Some(chosen.clone()), Some(queue)))
        .await
        .expect("add");

    assert_eq!(job.directory, Some(chosen));
}

#[tokio::test(start_paused = true)]
async fn a_job_in_a_queue_without_a_folder_takes_the_download_folder() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let queue = queue_with_folder(&fixture, None).await;

    let job = fixture.engine.add(add_to(None, Some(queue))).await.expect("add");

    assert_eq!(job.directory, Some(folder()));
}

#[tokio::test(start_paused = true)]
async fn a_name_the_server_suggests_keeps_the_folder_fixed_at_add() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture.protocol.suggest(URL, "report.pdf");

    let job = fixture.engine.add(add_to(None, None)).await.expect("add");
    let done = fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(done.directory, Some(folder()));
    assert!(fixture.storage.file(&folder().join("report.pdf")).is_some());
}
