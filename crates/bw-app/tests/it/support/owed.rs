//! The file work removals owe, as tests read it, and a second engine on
//! a first one's store and disk.

use std::path::PathBuf;
use std::sync::Arc;

use bw_app::AddJob;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{FileWork, MAX_STARTUP_WORK, RemovalWork, StatePort, StateWrite};

use super::{Fixture, GatedProtocol, Setup, folder};

/// A second engine on the first one's store and disk, as after a crash.
pub async fn start_again(fixture: &Fixture) -> Fixture {
    let setup = Setup {
        state: Arc::clone(&fixture.state),
        storage: Arc::clone(&fixture.storage),
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

/// A finished job, and where its file is.
pub async fn finished(fixture: &Fixture, name: &str) -> (JobId, PathBuf) {
    let add = AddJob {
        input: Locator::parse(&format!("https://example.com/{name}.bin")).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    let done = fixture.wait_for_state(id, State::Complete).await;
    (id, folder().join(done.name))
}

pub async fn owed(fixture: &Fixture) -> Vec<JobId> {
    let rows = fixture.state.removal_work(MAX_STARTUP_WORK).await.expect("read");
    rows.into_iter().map(|row| row.job).collect()
}

/// Owes moving `file` to the Trash for a job no longer listed.
pub async fn owe_trash(fixture: &Fixture, n: u64, file: PathBuf) {
    let row = RemovalWork {
        job: JobId::from_parts(n, u128::from(n)),
        work: FileWork::Trash(file),
    };
    let rows = vec![StateWrite::PutRemovalWork(row)];
    fixture.state.commit(rows).await.expect("seed");
}
