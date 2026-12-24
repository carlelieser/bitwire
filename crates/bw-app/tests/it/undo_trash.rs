//! Undo of a removal that moved a finished file to the Trash: the file
//! comes back from it when it can, and the job comes back either way.

use crate::support;

use std::sync::Arc;

use bw_app::Data;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_testkit::fakes::MemoryStorage;
use support::undo::{Undo, file_at_path, path};
use support::{GatedProtocol, Setup, body, folder};

#[tokio::test(start_paused = true)]
async fn a_trashed_file_comes_back_from_the_trash() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::Delete).await;
    assert_eq!(undo.fixture.storage.file(&path()), None);

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(restored.files_not_restored, Vec::<JobId>::new());
    assert_eq!(undo.fixture.storage.file(&path()).as_deref(), Some(&body()[..]));
    assert_eq!(undo.fixture.storage.trashed(&path()), None);
}

#[tokio::test(start_paused = true)]
async fn a_file_stays_in_the_trash_rather_than_replace_one_that_took_its_name() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::Delete).await;
    file_at_path(&undo.fixture.storage, b"someone else's").await;

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(restored.files_not_restored, vec![id]);
    assert_eq!(restored.jobs[0].id, id);
    let kept = undo.fixture.storage.file(&path());
    assert_eq!(kept.as_deref(), Some(&b"someone else's"[..]));
    assert_eq!(
        undo.fixture.storage.trashed(&path()).as_deref(),
        Some(&body()[..])
    );
}

#[tokio::test(start_paused = true)]
async fn a_trash_that_gives_nothing_back_still_returns_the_job() {
    let storage = MemoryStorage::default().with_folder(folder()).with_final_trash();
    let setup = Setup {
        storage: Arc::new(storage),
        ..Setup::default()
    };
    let undo = Undo::start_with(setup, GatedProtocol::open()).await;
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::Delete).await;

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(restored.files_not_restored, vec![id]);
    assert_eq!(
        undo.fixture.engine.job(id).await.map(|job| job.state),
        Ok(State::Complete)
    );
    assert_eq!(
        undo.fixture.storage.trashed(&path()).as_deref(),
        Some(&body()[..])
    );
}
