mod support;

use bw_app::AddJob;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use support::{BLOCK, Fixture, GatedProtocol, URL, body, folder};

const THEIRS: &[u8] = b"someone else's file";

fn download() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    }
}

/// A job that has fetched its first block and waits at the gate for the rest.
async fn downloading(fixture: &Fixture) -> JobRecord {
    let job = fixture.engine.add(download()).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes >= BLOCK).await
}

fn file(fixture: &Fixture, name: &str) -> Option<Vec<u8>> {
    fixture.storage.file(&folder().join(name))
}

#[tokio::test(start_paused = true)]
async fn a_name_a_file_has_is_numbered_at_add() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    fixture.storage.put_file(folder().join("file.bin"), THEIRS);

    let added = fixture.engine.add(download()).await.expect("add");

    assert_eq!(added.name, "file (1).bin");
}

#[tokio::test(start_paused = true)]
async fn a_file_that_takes_the_name_during_the_download_is_kept_and_the_job_numbered() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let job = downloading(&fixture).await;
    assert_eq!(job.name, "file.bin");
    fixture.storage.put_file(folder().join("file.bin"), THEIRS);

    fixture.protocol.release();

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(done.name, "file (1).bin");
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(THEIRS));
    assert_eq!(file(&fixture, "file (1).bin").as_deref(), Some(&body()[..]));
}
