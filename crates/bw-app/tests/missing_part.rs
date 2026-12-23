//! A job resumes from its stored segment map only as far as its part on
//! disk reaches (ARCHITECTURE §7.3): a part that is gone starts the
//! download over, so the file never finishes with ranges it never got.

mod support;

use bw_app::AddJob;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::TargetPath;
use bw_core::ports::{Preallocate, StoragePort};
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder};

fn target() -> TargetPath {
    TargetPath::new(folder().join("file.bin")).expect("absolute")
}

/// Deletes the job's part behind the engine's back.
async fn delete_part(fixture: &Fixture) {
    let storage = &fixture.storage;
    let part = storage
        .prepare(&target(), None, Preallocate::None)
        .await
        .expect("prepare");
    storage.discard(part).await.expect("discard");
}

#[tokio::test(start_paused = true)]
async fn a_job_whose_part_is_gone_downloads_every_byte_again() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    fixture.wait_for(id, |job| job.completed_bytes >= BLOCK).await;
    fixture.engine.pause(id).await.expect("pause");
    // Stopping waits for the transfer to close its part.
    fixture.engine.stop().await;
    delete_part(&fixture).await;
    let setup = Setup {
        state: fixture.state.clone(),
        storage: fixture.storage.clone(),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    fixture.engine.resume(id).await.expect("resume");
    fixture.wait_for_state(id, State::Complete).await;

    assert_eq!(
        fixture.storage.file(target().as_path()).as_deref(),
        Some(&body()[..]),
        "every byte came from the source"
    );
}
