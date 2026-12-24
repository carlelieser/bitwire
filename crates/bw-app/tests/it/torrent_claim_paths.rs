//! Which paths a job's claims cover (ARCHITECTURE §7.5): every folder of a
//! path folded as the strictest volume folds it, a finished torrent's
//! folder, and a torrent's files wherever it placed them.

use bw_app::{AppError, Data, NewTorrent, TorrentSource};
use bw_core::job::State;
use bw_core::path::ConflictPolicy;
use bw_core::ports::JobRecord;
use bw_testkit::fakes::Script;
use bw_testkit::torrent::{TorrentBuilder, Version};

use crate::support::settings;
use crate::support::swarm::{SwarmFixture, add_album, download, placed, slow, two_files, under};

async fn held() -> SwarmFixture {
    let fixture = SwarmFixture::beside_http(under(settings())).await;
    fixture.hold_queue().await;
    fixture
}

#[tokio::test(start_paused = true)]
async fn a_name_in_its_folder_spelled_in_another_case_is_numbered() {
    let fixture = held().await;
    let first = download("a", Some(placed("Downloads/album")));
    fixture.engine.add(first).await.expect("added");

    let second = download("a", Some(placed("downloads/ALBUM")));
    let job = fixture.engine.add(second).await.expect("added");

    assert_eq!(job.name, "a (1)");
}

#[tokio::test(start_paused = true)]
async fn a_folder_inside_a_torrents_folder_spelled_in_another_case_is_refused() {
    let fixture = held().await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let mut torrent = NewTorrent::new(TorrentSource::File(bytes));
    torrent.directory = Some(placed("Downloads"));
    let torrent = fixture.add_new(torrent).await;

    let refused = fixture
        .engine
        .add(download("b", Some(placed("downloads/album"))))
        .await;

    assert_eq!(
        refused,
        Err(AppError::FolderClaimed {
            torrent: torrent.id,
            row: Some(0),
            is_by_category: false,
        })
    );
}

#[tokio::test(start_paused = true)]
async fn a_folder_whose_name_starts_with_a_torrents_is_not_inside_it() {
    let fixture = held().await;
    add_album(&fixture).await;

    let job = fixture
        .engine
        .add(download("b", Some(placed("album2"))))
        .await
        .expect("added");

    assert_eq!(job.name, "b");
}

#[tokio::test(start_paused = true)]
async fn a_finished_torrent_still_holds_its_folder() {
    let fixture = SwarmFixture::beside_http(under(settings())).await;
    let torrent = add_album(&fixture).await;
    fixture
        .wait_for(torrent.id, |job| job.state == State::Complete)
        .await;

    let refused = fixture.engine.add(download("b", Some(placed("album")))).await;

    assert_eq!(
        refused,
        Err(AppError::FolderClaimed {
            torrent: torrent.id,
            row: Some(0),
            is_by_category: false,
        })
    );
}

#[tokio::test(start_paused = true)]
async fn a_name_numbered_past_the_bound_is_refused() {
    let fixture = held().await;
    fixture.storage.put_file(placed("x.bin"), b"theirs");
    for number in 1..=9_999 {
        fixture
            .storage
            .put_file(placed(&format!("x ({number}).bin")), b"theirs");
    }

    let refused = fixture.engine.add(download("x.bin", None)).await;

    assert_eq!(refused, Err(AppError::NamesExhausted("x.bin".to_owned())));
}

/// A finished single-file torrent whose file was numbered at its finish,
/// outside its root: `file.bin` was taken while it waited to retry.
async fn renamed_single_file(fixture: &SwarmFixture) -> JobRecord {
    let data: Vec<u8> = (0..64_000).map(|index| (index % 239) as u8).collect();
    let builder = TorrentBuilder::new("file.bin", Version::V1)
        .piece_length(32_768)
        .single(data.clone());
    let failing_once = Script {
        fail_after: Some(1),
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &[data], failing_once);
    let torrent = fixture.add(TorrentSource::File(bytes)).await;
    fixture
        .wait_for(torrent.id, |job| job.state == State::Waiting)
        .await;
    // The retry waits an hour of paused time, which passes only once every
    // task waits, so the file is there before the retry looks.
    fixture.storage.put_file(placed("file.bin"), b"theirs");
    fixture
        .wait_for(torrent.id, |job| job.state == State::Complete)
        .await
}

async fn add_over_renamed_file(fixture: &SwarmFixture) -> JobRecord {
    let mut over = download("file (1).bin", None);
    over.conflict = Some(ConflictPolicy::Overwrite);
    fixture.engine.add(over).await.expect("added")
}

#[tokio::test(start_paused = true)]
async fn a_download_onto_a_torrents_file_outside_its_folder_is_numbered() {
    let fixture = SwarmFixture::beside_http(under(slow())).await;
    let torrent = renamed_single_file(&fixture).await;
    assert!(fixture.storage.file(&placed("file (1).bin")).is_some());

    let http = add_over_renamed_file(&fixture).await;

    assert_ne!(http.name, "file (1).bin");
    let kept = fixture.engine.job(torrent.id).await.expect("job");
    assert!(!kept.is_file_replaced, "the download took the torrent's file");
}

#[tokio::test(start_paused = true)]
async fn a_removed_torrents_file_outside_its_folder_is_held_while_undo_can_bring_it_back() {
    let fixture = SwarmFixture::beside_http(under(slow())).await;
    let torrent = renamed_single_file(&fixture).await;
    let removal = fixture
        .engine
        .remove(torrent.id, Data::KeepFinished)
        .await
        .expect("removed");
    assert!(removal.is_some(), "Undo can bring it back");

    let http = add_over_renamed_file(&fixture).await;

    assert_ne!(http.name, "file (1).bin");
}

/// A finished single-file torrent that, renamed at its finish, took the
/// name of a download added while it waited: only the finish's own check
/// stands between them, so the download overwriting it marks the torrent.
#[tokio::test(start_paused = true)]
async fn a_download_finishing_over_a_torrents_renamed_file_marks_the_torrent_replaced() {
    let fixture = SwarmFixture::beside_http(under(slow())).await;
    let data: Vec<u8> = (0..64_000).map(|index| (index % 239) as u8).collect();
    let builder = TorrentBuilder::new("file.bin", Version::V1)
        .piece_length(32_768)
        .single(data.clone());
    let failing_once = Script {
        fail_after: Some(1),
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &[data], failing_once);
    let torrent = fixture.add(TorrentSource::File(bytes)).await;
    fixture
        .wait_for(torrent.id, |job| job.state == State::Waiting)
        .await;
    let http = add_over_renamed_file(&fixture).await;
    fixture.engine.pause(http.id).await.expect("paused");
    fixture.storage.put_file(placed("file.bin"), b"theirs");
    fixture
        .wait_for(torrent.id, |job| job.state == State::Complete)
        .await;
    assert!(
        fixture.storage.file(&placed("file (1).bin")).is_some(),
        "the torrent took file (1).bin"
    );

    fixture.engine.resume(http.id).await.expect("resumed");
    fixture
        .wait_for(http.id, |job| job.state == State::Complete)
        .await;

    let torrent = fixture.engine.job(torrent.id).await.expect("job");
    assert!(torrent.is_file_replaced, "the torrent still owns the file");
}
