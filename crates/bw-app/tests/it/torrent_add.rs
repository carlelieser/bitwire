//! Adding torrent jobs from `.torrent` bytes and magnet links (FEATURES
//! F-2.10): one input per torrent, its rows stored beside the job, and
//! duplicates found by any hash the torrent has.

use std::sync::Arc;

use bw_app::{AddJob, AppError, Data, NewTorrent, TorrentRefusal, TorrentSource};
use bw_core::api::add::OnDuplicate;
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
use bw_core::torrent::{FilePriority, InfoHashes, StoredMetainfo};
use bw_testkit::torrent::{TorrentBuilder, Version};

use crate::support::swarm::{SwarmFixture, two_files};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test(start_paused = true)]
async fn a_torrent_file_is_stored_under_the_magnet_link_of_its_hashes() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let (builder, _) = two_files(Version::Hybrid);
    let bytes = Arc::new(builder.build());
    let (v1, v2) = builder.info_hashes();

    let job = fixture.add(TorrentSource::File(Arc::clone(&bytes))).await;

    let expected = format!("magnet:?xt=urn:btih:{}&xt=urn:btmh:1220{}", hex(&v1), hex(&v2));
    assert_eq!(job.input, Locator::parse(&expected).unwrap());
    assert_eq!(job.name, "album");
    assert_eq!(job.total_bytes, Some(70_000));
    let torrent = fixture
        .state
        .torrent(job.id)
        .await
        .unwrap()
        .expect("torrent stored");
    assert_eq!(torrent.metainfo, Some(StoredMetainfo::Torrent(bytes)));
    let progress = fixture
        .state
        .torrent_progress(job.id)
        .await
        .unwrap()
        .expect("progress stored");
    let normal = progress
        .priorities
        .iter()
        .filter(|priority| **priority == FilePriority::Normal);
    assert_eq!(normal.count(), 2, "both files, not the hybrid's padding");
    assert_eq!(progress.have.count(), 0);
}

#[tokio::test(start_paused = true)]
async fn priorities_choose_what_downloads_and_one_file_must() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let (builder, _) = two_files(Version::V1);
    let with = |priorities: Vec<FilePriority>| NewTorrent {
        priorities: Some(priorities),
        ..NewTorrent::new(TorrentSource::File(Arc::new(builder.build())))
    };

    let job = fixture
        .add_new(with(vec![FilePriority::Skip, FilePriority::High]))
        .await;
    let none = fixture
        .engine
        .add_torrents(vec![with(vec![FilePriority::Skip; 2])], OnDuplicate::Add)
        .await;
    let short = fixture
        .engine
        .add_torrents(vec![with(vec![FilePriority::Normal])], OnDuplicate::Add)
        .await;

    assert_eq!(job.total_bytes, Some(30_000));
    assert_eq!(none, Err(AppError::Torrent(TorrentRefusal::NothingSelected)));
    assert_eq!(short, Err(AppError::Torrent(TorrentRefusal::Priorities)));
    assert_eq!(fixture.engine.jobs().await.unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_file_that_is_not_a_torrent_adds_nothing() {
    let fixture = SwarmFixture::start().await;

    let added = fixture
        .engine
        .add_torrents(
            vec![NewTorrent::new(TorrentSource::File(Arc::new(
                b"d4:spam".to_vec(),
            )))],
            OnDuplicate::Add,
        )
        .await;

    assert!(
        matches!(added, Err(AppError::Torrent(TorrentRefusal::Metainfo(_)))),
        "{added:?}"
    );
    assert!(fixture.engine.jobs().await.unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_magnet_link_is_kept_whole_beside_the_input_of_its_hashes() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let hash = "c12fe1c06bba254a9dc9f519b335aa7c1367a88a";
    let link = format!("magnet:?xt=urn:btih:{hash}&dn=Disk%20image&tr=https%3A%2F%2Ft.example%2Fa");

    let job = fixture
        .engine
        .add(AddJob {
            input: Locator::parse(&link).unwrap(),
            directory: None,
            queue: None,
        })
        .await
        .expect("magnet added");

    assert_eq!(
        job.input,
        Locator::parse(&format!("magnet:?xt=urn:btih:{hash}")).unwrap()
    );
    assert_eq!(job.name, "Disk image");
    assert_eq!(job.total_bytes, None);
    let torrent = fixture
        .state
        .torrent(job.id)
        .await
        .unwrap()
        .expect("torrent stored");
    assert_eq!(torrent.magnet.as_deref(), Some(link.as_str()));
    assert_eq!(torrent.metainfo, None);
    assert_eq!(fixture.state.torrent_progress(job.id).await.unwrap(), None);
}

#[tokio::test(start_paused = true)]
async fn one_torrent_added_again_by_any_of_its_hashes_is_a_duplicate() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let (builder, _) = two_files(Version::Hybrid);
    let first = fixture.add(TorrentSource::File(Arc::new(builder.build()))).await;
    let (v1, v2) = builder.info_hashes();
    let links = [
        format!("magnet:?xt=urn:btih:{}", hex(&v1)),
        format!("magnet:?xt=urn:btmh:1220{}&dn=other", hex(&v2)),
    ];

    for link in links {
        let again = NewTorrent::new(TorrentSource::Magnet(link.clone()));
        let added = fixture.engine.add_torrents(vec![again], OnDuplicate::Error).await;

        assert_eq!(added, Err(AppError::Duplicate(first.id)), "{link}");
    }
    let v1_only = InfoHashes::new(Some(v1), None).unwrap();
    let repeated = vec![
        NewTorrent::new(TorrentSource::Magnet(v1_only.magnet())),
        NewTorrent::new(TorrentSource::Magnet(v1_only.magnet())),
    ];
    let skipped = fixture
        .engine
        .add_torrents(repeated, OnDuplicate::Skip)
        .await
        .unwrap();
    assert!(skipped.jobs.is_empty());
    assert_eq!(
        skipped.skipped.iter().map(|job| job.id).collect::<Vec<_>>(),
        vec![first.id]
    );
}

#[tokio::test(start_paused = true)]
async fn undo_brings_a_removed_torrent_back_with_its_rows() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let (builder, _) = two_files(Version::V2);
    let job = fixture.add(TorrentSource::File(Arc::new(builder.build()))).await;
    let torrent = fixture.state.torrent(job.id).await.unwrap();
    let progress = fixture.state.torrent_progress(job.id).await.unwrap();

    let removed = fixture.engine.remove(job.id, Data::Keep).await.unwrap();
    let removal = fixture
        .engine
        .keep_for_undo(removed.into_iter().collect())
        .unwrap();
    assert_eq!(fixture.state.torrent(job.id).await.unwrap(), None);
    fixture.engine.restore(removal).await.unwrap();

    assert_eq!(fixture.state.torrent(job.id).await.unwrap(), torrent);
    assert_eq!(fixture.state.torrent_progress(job.id).await.unwrap(), progress);
}

#[tokio::test(start_paused = true)]
async fn a_link_that_takes_a_hash_from_each_of_two_torrents_is_refused_and_replaces_neither() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let (album, _) = two_files(Version::Hybrid);
    let other = TorrentBuilder::new("other", Version::Hybrid).file(&["c.bin"], vec![7; 1_000]);
    let first = fixture.add(TorrentSource::File(Arc::new(album.build()))).await;
    let second = fixture.add(TorrentSource::File(Arc::new(other.build()))).await;
    let crafted = InfoHashes::new(Some(album.info_hashes().0), Some(other.info_hashes().1)).unwrap();

    let again = NewTorrent::new(TorrentSource::Magnet(crafted.magnet()));
    let added = fixture
        .engine
        .add_torrents(vec![again], OnDuplicate::Replace)
        .await;

    assert_eq!(added, Err(AppError::Torrent(TorrentRefusal::TwoTorrents)));
    let left: Vec<_> = fixture
        .engine
        .jobs()
        .await
        .unwrap()
        .iter()
        .map(|job| job.id)
        .collect();
    assert_eq!(left, vec![first.id, second.id]);
}

#[tokio::test(start_paused = true)]
async fn a_torrent_added_again_is_found_without_reading_every_job() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let (builder, _) = two_files(Version::Hybrid);
    let first = fixture.add(TorrentSource::File(Arc::new(builder.build()))).await;
    let reads = fixture.state.job_list_reads();

    let v1_only = InfoHashes::new(Some(builder.info_hashes().0), None).unwrap();
    let again = NewTorrent::new(TorrentSource::Magnet(v1_only.magnet()));
    let added = fixture.engine.add_torrents(vec![again], OnDuplicate::Error).await;

    assert_eq!(added, Err(AppError::Duplicate(first.id)));
    assert_eq!(
        fixture.state.job_list_reads(),
        reads,
        "the jobs were read one by one"
    );
}
