//! What a torrent job holds (ARCHITECTURE §6.3, §7.5): its folder with
//! every path below it and its part store, as one claim no other job
//! shares, whatever its state; and the finished files it replaces or
//! that replace its own.

use std::path::PathBuf;

use bw_app::{AddJob, AppError, Data, NewJob, Settings, TorrentSource};
use bw_core::api::settings::SettingsPatch;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::JobRecord;
use bw_testkit::fakes::Script;
use bw_testkit::torrent::{TorrentBuilder, Version};

use crate::support::swarm::{SwarmFixture, placed, slow, two_files};
use crate::support::{Setup, URL, body, folder, settings};

fn under(settings: Settings) -> Setup {
    Setup {
        settings,
        ..Setup::default()
    }
}

async fn held() -> SwarmFixture {
    let fixture = SwarmFixture::beside_http(under(settings())).await;
    fixture.hold_queue().await;
    fixture
}

/// A download of [`URL`] named `name` in `directory`.
fn download(name: &str, directory: Option<PathBuf>) -> NewJob {
    let mut new = NewJob::from(AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory,
        queue: None,
    });
    new.name = Some(name.to_owned());
    new
}

async fn add_album(fixture: &SwarmFixture) -> JobRecord {
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    fixture.add(TorrentSource::File(bytes)).await
}

#[tokio::test(start_paused = true)]
async fn a_download_named_as_a_torrents_part_store_is_numbered() {
    let fixture = held().await;
    add_album(&fixture).await;

    let job = fixture
        .engine
        .add(download("album.parts", None))
        .await
        .expect("added");

    assert_eq!(job.name, "album (1).parts");
}

#[tokio::test(start_paused = true)]
async fn a_torrent_whose_part_store_a_download_holds_is_numbered() {
    let fixture = held().await;
    fixture
        .engine
        .add(download("album.parts", None))
        .await
        .expect("added");

    let torrent = add_album(&fixture).await;

    assert_eq!(torrent.name, "album (1)");
}

#[tokio::test(start_paused = true)]
async fn no_download_is_added_inside_a_torrents_folder() {
    let fixture = held().await;
    add_album(&fixture).await;

    let refused = fixture
        .engine
        .add(download("a.bin", Some(folder().join("album"))))
        .await;

    assert_eq!(refused, Err(AppError::NameTaken("album".to_owned())));
}

#[tokio::test(start_paused = true)]
async fn a_torrent_around_a_downloads_file_is_numbered() {
    let fixture = held().await;
    let inside = download("a.bin", Some(folder().join("album")));
    fixture.engine.add(inside).await.expect("added");

    let torrent = add_album(&fixture).await;

    assert_eq!(torrent.name, "album (1)");
}

#[tokio::test(start_paused = true)]
async fn a_removed_torrent_keeps_its_folder_while_undo_can_bring_it_back() {
    let fixture = held().await;
    let torrent = add_album(&fixture).await;
    let removed = fixture
        .engine
        .remove(torrent.id, Data::Keep)
        .await
        .expect("removed");
    fixture.engine.keep_for_undo(removed.into_iter().collect());

    let refused = fixture
        .engine
        .add(download("a.bin", Some(folder().join("album"))))
        .await;

    assert_eq!(refused, Err(AppError::NameTaken("album".to_owned())));
}

#[tokio::test(start_paused = true)]
async fn a_torrent_that_overwrites_a_finished_download_takes_its_file() {
    let overwriting = Settings {
        conflict: ConflictPolicy::Overwrite,
        ..settings()
    };
    let fixture = SwarmFixture::beside_http(under(overwriting)).await;
    let inside = download("a.bin", Some(folder().join("album")));
    let http = fixture.engine.add(inside).await.expect("added");
    fixture
        .wait_for(http.id, |job| job.state == State::Complete)
        .await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());

    let torrent = fixture.add(TorrentSource::File(bytes)).await;
    fixture
        .wait_for(torrent.id, |job| job.state == State::Complete)
        .await;

    let replaced = fixture.engine.job(http.id).await.expect("job");
    assert!(replaced.is_file_replaced, "the download still owns the file");
    fixture
        .engine
        .remove(http.id, Data::Delete)
        .await
        .expect("removed");
    assert_eq!(
        fixture.storage.file(&placed("album/a.bin")).as_deref(),
        Some(&contents[0][..]),
        "removing the download trashed the torrent's file"
    );
}

#[tokio::test(start_paused = true)]
async fn a_download_that_overwrites_a_finished_torrents_file_takes_it() {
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
    // Taken while the job waits to retry, so its finish numbers its file
    // outside its folder.
    fixture.storage.put_file(placed("file.bin"), b"theirs");
    fixture
        .wait_for(torrent.id, |job| job.state == State::Complete)
        .await;
    let mut over = download("file (1).bin", None);
    over.conflict = Some(ConflictPolicy::Overwrite);

    let http = fixture.engine.add(over).await.expect("added");
    fixture
        .wait_for(http.id, |job| job.state == State::Complete)
        .await;

    let replaced = fixture.engine.job(torrent.id).await.expect("job");
    assert!(replaced.is_file_replaced, "the torrent still owns the file");
    fixture
        .engine
        .remove(torrent.id, Data::Delete)
        .await
        .expect("removed");
    assert_eq!(
        fixture.storage.file(&placed("file (1).bin")).as_deref(),
        Some(&body()[..]),
        "removing the torrent trashed the download's file"
    );
}

#[tokio::test(start_paused = true)]
async fn a_torrent_writes_where_its_category_folder_is_when_it_starts() {
    let sorting = Settings {
        sort_by_category: true,
        ..settings()
    };
    let fixture = SwarmFixture::beside_http(under(sorting)).await;
    fixture.hold_queue().await;
    let torrent = add_album(&fixture).await;
    let moved = SettingsPatch {
        default_dir: Some(folder().join("elsewhere").display().to_string()),
        ..SettingsPatch::default()
    };
    fixture.engine.patch_settings(&moved).await.expect("patched");
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("queue runs");

    let done = fixture
        .wait_for(torrent.id, |job| job.state == State::Complete)
        .await;

    let category = done.directory.clone().expect("a folder");
    assert_eq!(category.parent(), Some(folder().join("elsewhere").as_path()));
    assert!(
        !done.is_folder_by_category,
        "the folder still follows the category"
    );
    let file = category.join("album").join("a.bin");
    assert!(fixture.storage.file(&file).is_some(), "not written at {file:?}");
}
