//! How torrent jobs stop (ARCHITECTURE §6.3): a full disk, removal and
//! Undo, a restart, Re-download, and a swarm that runs out of retries.

use bw_app::{Data, NewTorrent, TorrentSource};
use bw_core::job::{PauseReason, State};
use bw_core::path::TargetPath;
use bw_core::ports::{StatePort, StoragePort};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout};
use bw_testkit::fakes::{MemoryStorage, Script};
use bw_testkit::torrent::Version;

use crate::support::swarm::{SwarmFixture, is_paused, part_of, placed, slow, two_files};
use crate::support::{Setup, folder, settings};

#[tokio::test(start_paused = true)]
async fn a_volume_without_room_for_the_selected_bytes_pauses_before_joining() {
    let storage = MemoryStorage::default().with_free_space(folder(), "Data", 50_000);
    let setup = Setup {
        storage: std::sync::Arc::new(storage),
        ..Setup::default()
    };
    let fixture = SwarmFixture::start_with(setup, Default::default()).await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());

    let job = fixture.add(TorrentSource::File(bytes)).await;
    let paused = fixture.wait_for(job.id, |job| is_paused(job.state)).await;

    let disk_full = State::Paused {
        reason: PauseReason::DiskFull,
        resume_step: None,
    };
    assert_eq!(paused.state, disk_full);
    assert_eq!(paused.disk_full.and_then(|full| full.needed_bytes), Some(20_000));
    assert_eq!(fixture.swarm.told(job.id).joins, 0);
}

#[tokio::test(start_paused = true)]
async fn the_room_counts_the_part_store_the_selection_may_grow() {
    let storage = MemoryStorage::default().with_free_space(folder(), "Data", 50_000);
    let setup = Setup {
        storage: std::sync::Arc::new(storage),
        ..Setup::default()
    };
    let fixture = SwarmFixture::start_with(setup, None).await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let priorities = vec![FilePriority::Normal, FilePriority::Skip];
    let torrent = Metainfo::parse(&bytes).expect("a torrent");
    let bound = PartStoreLayout::of(&torrent).bound(&torrent, &priorities);
    let new = NewTorrent {
        priorities: Some(priorities),
        ..NewTorrent::new(TorrentSource::File(bytes))
    };

    let job = fixture.add_new(new).await;
    let paused = fixture.wait_for(job.id, |job| is_paused(job.state)).await;

    // The selected 40,000 bytes fit; with the store's bound they do not,
    // and the gap shown counts the bound (A-126).
    let gap = (40_000 + bound).checked_sub(50_000);
    assert!(gap.is_some(), "the bound is {bound}");
    assert_eq!(paused.disk_full.and_then(|full| full.needed_bytes), gap);
    assert!(matches!(
        paused.state,
        State::Paused {
            reason: PauseReason::DiskFull,
            ..
        }
    ));
    assert_eq!(fixture.swarm.told(job.id).joins, 0);
}

#[tokio::test(start_paused = true)]
async fn a_disk_that_fills_mid_download_pauses_the_job_as_disk_full() {
    let fixture = SwarmFixture::start().await;
    fixture.storage.fill_disk();
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());

    let job = fixture.add(TorrentSource::File(bytes)).await;
    let paused = fixture.wait_for(job.id, |job| is_paused(job.state)).await;

    assert!(matches!(
        paused.state,
        State::Paused {
            reason: PauseReason::DiskFull,
            ..
        }
    ));
    assert_eq!(fixture.swarm.told(job.id).joins, 1);
    assert!(!fixture.swarm.told(job.id).is_live);
}

#[tokio::test(start_paused = true)]
async fn removing_an_unfinished_torrent_deletes_its_parts() {
    let fixture = SwarmFixture::start_with(
        Setup {
            settings: slow(),
            ..Setup::default()
        },
        Default::default(),
    )
    .await;
    let (builder, contents) = two_files(Version::V1);
    let script = Script {
        fail_after: Some(3),
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &contents, script);
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Waiting).await;
    assert!(part_of(&fixture.storage, "album/a.bin").await.is_some());

    fixture.engine.remove(job.id, Data::KeepFinished).await.unwrap();

    assert_eq!(part_of(&fixture.storage, "album/a.bin").await, None);
    assert_eq!(part_of(&fixture.storage, "album/b.bin").await, None);
}

#[tokio::test(start_paused = true)]
async fn removing_a_finished_torrent_with_its_data_trashes_each_file_and_undo_brings_them_back() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::Hybrid);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    let removed = fixture.engine.remove(job.id, Data::Delete).await.unwrap();
    let removal = removed.expect("the removal can be undone");

    assert_eq!(fixture.storage.file(&placed("album/a.bin")), None);
    assert_eq!(
        fixture.storage.trashed(&placed("album/b.bin")),
        Some(contents[1].clone())
    );
    let restored = fixture.engine.restore(removal).await.unwrap();
    assert!(restored.files_not_restored.is_empty());
    assert_eq!(
        fixture.storage.file(&placed("album/a.bin")),
        Some(contents[0].clone())
    );
    assert_eq!(
        fixture.storage.file(&placed("album/b.bin")),
        Some(contents[1].clone())
    );
}

#[tokio::test(start_paused = true)]
async fn a_restarted_engine_finishes_from_the_stored_bitfield() {
    let setup = Setup {
        settings: slow(),
        ..Setup::default()
    };
    let fixture = SwarmFixture::start_with(setup, Default::default()).await;
    let (builder, contents) = two_files(Version::V1);
    let script = Script {
        fail_after: Some(3),
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &contents, script);
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Waiting).await;

    let fixture = fixture.restart(slow()).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    assert_eq!(fixture.swarm.told(job.id).joins, 2);
    assert_eq!(
        fixture.storage.file(&placed("album/a.bin")),
        Some(contents[0].clone())
    );
    assert_eq!(
        fixture.storage.file(&placed("album/b.bin")),
        Some(contents[1].clone())
    );
}

#[tokio::test(start_paused = true)]
async fn re_download_fetches_every_piece_again_and_a_torrent_link_is_never_replaced() {
    // No retries: the first failure fails the job, two pieces on disk.
    let once = bw_app::Settings {
        max_attempts: 0,
        ..settings()
    };
    let fixture = SwarmFixture::start_with(
        Setup {
            settings: once,
            ..Setup::default()
        },
        Default::default(),
    )
    .await;
    let (builder, contents) = two_files(Version::V1);
    let script = Script {
        fail_after: Some(2),
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &contents, script);
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture
        .wait_for(job.id, |job| matches!(job.state, State::Failed(_)))
        .await;
    let failed = fixture.state.torrent_progress(job.id).await.unwrap().unwrap();
    assert_eq!(failed.have.count(), 2);
    let other = bw_core::locator::Locator::parse(&format!("magnet:?xt=urn:btih:{}", "b".repeat(40))).unwrap();

    let refused = fixture.engine.refresh_source(job.id, other).await;
    let retried = fixture.engine.retry(job.id, true).await.unwrap();

    assert!(
        matches!(refused, Err(bw_app::AppError::InvalidInput(_))),
        "{refused:?}"
    );
    assert_eq!(retried.completed_bytes, 0);
    let progress = fixture.state.torrent_progress(job.id).await.unwrap().unwrap();
    assert_eq!(progress.have.count(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_swarm_that_never_gives_a_piece_runs_out_of_retries() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::V1);
    let script = Script {
        fail_after: Some(0),
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &contents, script);
    let job = fixture.add(TorrentSource::File(bytes)).await;
    let attempts = usize::try_from(settings().max_attempts).unwrap() + 1;

    // Stops looking once the job joined more often than it may.
    let (engine, swarm) = (&fixture.engine, &fixture.swarm);
    fixture
        .until("the job fail or join too often", async || {
            let job = engine.job(job.id).await.expect("job exists");
            let is_done = matches!(job.state, State::Failed(_)) || swarm.told(job.id).joins > attempts;
            if is_done { Ok(()) } else { Err(format!("{job:?}")) }
        })
        .await;

    let failed = fixture.engine.job(job.id).await.unwrap();
    assert!(matches!(failed.state, State::Failed(_)), "{failed:?}");
    assert_eq!(fixture.swarm.told(job.id).joins, attempts);
}

#[tokio::test(start_paused = true)]
async fn a_finished_torrent_keeps_its_part_store_until_it_is_removed() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let new = NewTorrent {
        priorities: Some(vec![FilePriority::Normal, FilePriority::Skip]),
        ..NewTorrent::new(TorrentSource::File(bytes))
    };
    let job = fixture.add_new(new).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;
    let store = TargetPath::new(placed("album.parts")).expect("absolute");

    let kept = fixture.storage.part_size(&store).await.expect("part_size");
    assert!(kept.is_some(), "the finished job lost the store it seeds from");

    fixture.engine.remove(job.id, Data::Keep).await.expect("removed");
    let left = fixture.storage.part_size(&store).await.expect("part_size");
    assert_eq!(left, None, "the store outlived its job");
    assert_eq!(
        fixture.storage.file(&placed("album/a.bin")),
        Some(contents[0].clone())
    );
}

#[tokio::test(start_paused = true)]
async fn a_selected_file_with_no_place_fails_the_job_and_writes_nowhere() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let job = fixture.add(TorrentSource::File(bytes)).await;
    let mut torrent = fixture.state.torrent(job.id).await.unwrap().expect("torrent");
    torrent.placed = vec!["album/a.bin".to_owned(), String::new()];
    let write = bw_core::ports::StateWrite::PutTorrent {
        job: job.id,
        torrent: Box::new(torrent),
    };
    fixture.state.commit(vec![write]).await.expect("stored");

    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("queue runs");
    let failed = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    let message = failed.failure_message().cloned().unwrap_or_default();
    assert!(message.contains("file 1 has no place"), "{message}");
    assert_eq!(fixture.swarm.told(job.id).joins, 0);
}
