//! A torrent job's folder from its add to its first run (ARCHITECTURE
//! §7.5): the root it settles on then, and what a removal before that run
//! leaves alone.

use std::sync::Arc;

use bw_app::{Data, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::job::{JobErrorKind, State};
use bw_core::path::TargetPath;
use bw_core::ports::{FailureDetail, Preallocate, StoragePort};
use bw_testkit::fakes::MemoryStorage;

use crate::support::swarm::{SwarmFixture, add_album, download, placed, under};
use crate::support::{Setup, folder, idle, settings, within};

/// Leaves another program's part at `target`, as if a download had begun.
/// The length of the part [`put_part`] writes.
const THEIRS_LEN: u64 = 6;

async fn put_part(storage: &MemoryStorage, target: &TargetPath) {
    let part = storage
        .prepare(target, None, Preallocate::None)
        .await
        .expect("part");
    let theirs = bytes::Bytes::from_static(b"theirs");
    storage.write_at(&part, 0, theirs).await.expect("written");
    storage.close(part).await.expect("closed");
}

fn target(path: std::path::PathBuf) -> TargetPath {
    TargetPath::new(path).expect("target")
}

#[tokio::test(start_paused = true)]
async fn an_add_while_a_torrent_settles_its_root_never_takes_that_root() {
    let meeting = MemoryStorage::default()
        .with_folder(folder())
        .with_exists_rendezvous(placed("album (1)"));
    let storage = Arc::new(meeting);
    let setup = Setup {
        storage: storage.clone(),
        ..Setup::default()
    };
    let fixture = SwarmFixture::beside_http(setup).await;
    fixture.hold_queue().await;
    let torrent = add_album(&fixture).await;
    // A folder, which Rename numbers around; a file there is refused.
    storage.put_folder(placed("album"));
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("queue runs");
    within(storage.rendezvous_held())
        .await
        .expect("the first run checks album (1)");

    // Only an add that does not wait for the first run checks the same
    // name; once every task waits, no such check is coming.
    let adding = fixture.engine.add(download("album (1)", None));
    let releasing = async {
        idle().await;
        storage.release_rendezvous();
    };
    let both = async { tokio::join!(adding, releasing) };
    let (added, ()) = within(both).await.expect("the add ends");

    let done = fixture
        .wait_for(torrent.id, |job| job.state == State::Complete)
        .await;
    assert_eq!(done.name, "album (1)");
    assert_ne!(added.expect("added").name, "album (1)");
}

#[tokio::test(start_paused = true)]
async fn a_torrent_whose_root_is_a_folder_already_is_numbered_under_rename() {
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_folder(placed("album"));
    let setup = Setup {
        storage: Arc::new(storage),
        ..Setup::default()
    };
    let fixture = SwarmFixture::beside_http(setup).await;

    let torrent = add_album(&fixture).await;
    let done = fixture
        .wait_for(torrent.id, |job| job.state == State::Complete)
        .await;

    assert_eq!(done.name, "album (1)");
    let file = fixture.storage.file(&placed("album (1)/a.bin"));
    assert!(file.is_some(), "the torrent wrote outside album (1)");
}

#[tokio::test(start_paused = true)]
async fn a_torrent_whose_every_numbered_root_is_taken_fails_with_no_free_name() {
    let fixture = SwarmFixture::beside_http(under(settings())).await;
    fixture.hold_queue().await;
    let torrent = add_album(&fixture).await;
    fixture.storage.put_folder(placed("album"));
    for number in 1..=9_999 {
        fixture
            .storage
            .put_file(placed(&format!("album ({number})")), b"theirs");
    }

    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("queue runs");
    let done = fixture
        .wait_for(torrent.id, |job| matches!(job.state, State::Failed(_)))
        .await;

    let is_file_exists =
        matches!(&done.state, State::Failed(failed) if failed.kind == JobErrorKind::FileExists);
    assert!(is_file_exists, "{:?}", done.state);
    assert_eq!(done.failure_detail(), Some(FailureDetail::NamesExhausted));
    assert!(fixture.storage.file(&placed("album (10000)/a.bin")).is_none());
}

#[tokio::test(start_paused = true)]
async fn removing_a_torrent_before_it_runs_leaves_a_part_at_its_store() {
    let fixture = SwarmFixture::beside_http(under(settings())).await;
    fixture.hold_queue().await;
    let torrent = add_album(&fixture).await;
    let store = target(placed("album.parts"));
    put_part(&fixture.storage, &store).await;

    fixture
        .engine
        .remove(torrent.id, Data::Delete)
        .await
        .expect("removed");

    assert_eq!(fixture.storage.part_len(store.as_path()), Some(THEIRS_LEN));
}

#[tokio::test(start_paused = true)]
async fn removing_a_torrent_before_it_runs_leaves_a_download_in_its_old_folder() {
    let sorting = Settings {
        sort_by_category: true,
        ..settings()
    };
    let fixture = SwarmFixture::beside_http(under(sorting)).await;
    fixture.hold_queue().await;
    let torrent = add_album(&fixture).await;
    let old = torrent.directory.clone().expect("a category folder");
    let moved = SettingsPatch {
        default_dir: Some(folder().join("elsewhere").display().to_string()),
        ..SettingsPatch::default()
    };
    fixture.engine.patch_settings(&moved).await.expect("patched");
    let theirs = download("album.parts", Some(old.clone()));
    let http = fixture.engine.add(theirs).await.expect("added");
    assert_eq!(http.name, "album.parts");
    let part = target(old.join("album.parts"));
    put_part(&fixture.storage, &part).await;

    fixture
        .engine
        .remove(torrent.id, Data::Delete)
        .await
        .expect("removed");

    assert_eq!(fixture.storage.part_len(part.as_path()), Some(THEIRS_LEN));
}
