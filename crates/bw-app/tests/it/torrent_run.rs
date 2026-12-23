//! Running torrent jobs on the fake swarm (ARCHITECTURE §6.3): files laid
//! out below the job's name, progress as the verified-piece bitfield,
//! pause, failure, removal, and restart as for any job.

use std::time::Duration;

use bw_app::{Data, NewTorrent, TorrentSource};
use bw_core::job::{PauseReason, State};
use bw_core::ports::StatePort;
use bw_core::torrent::FilePriority;
use bw_testkit::fakes::{MemoryStorage, Script};
use bw_testkit::torrent::Version;

use crate::support::swarm::{SwarmFixture, placed, two_files};
use crate::support::{Setup, folder, settings};

/// Settings under which a failed attempt waits an hour to try again.
fn slow() -> bw_app::Settings {
    bw_app::Settings {
        retry_base: Duration::from_secs(3600),
        retry_cap: Duration::from_secs(3600),
        ..settings()
    }
}

fn is_paused(state: State) -> bool {
    matches!(state, State::Paused { .. })
}

#[tokio::test(start_paused = true)]
async fn each_version_completes_with_the_torrent_bytes_in_its_files() {
    for version in [Version::V1, Version::V2, Version::Hybrid] {
        let fixture = SwarmFixture::start().await;
        let (builder, contents) = two_files(version);
        let bytes = fixture.seed(&builder, &contents, Script::default());

        let job = fixture.add(TorrentSource::File(bytes)).await;
        let done = fixture.wait_for(job.id, |job| job.state == State::Complete).await;

        assert_eq!(
            fixture.storage.file(&placed("album/a.bin")),
            Some(contents[0].clone())
        );
        assert_eq!(
            fixture.storage.file(&placed("album/b.bin")),
            Some(contents[1].clone())
        );
        assert_eq!((done.completed_bytes, done.total_bytes), (70_000, Some(70_000)));
        let progress = fixture.state.torrent_progress(job.id).await.unwrap().unwrap();
        assert!(progress.have.is_full(), "{version:?}");
        assert!(!fixture.swarm.told(job.id).is_live, "{version:?} left the swarm");
    }
}

#[tokio::test(start_paused = true)]
async fn a_skipped_file_is_never_written() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let new = NewTorrent {
        priorities: Some(vec![FilePriority::Normal, FilePriority::Skip]),
        ..NewTorrent::new(TorrentSource::File(bytes))
    };

    let job = fixture.add_new(new).await;
    let done = fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    assert_eq!(
        fixture.storage.file(&placed("album/a.bin")),
        Some(contents[0].clone())
    );
    assert_eq!(fixture.storage.file(&placed("album/b.bin")), None);
    assert_eq!(fixture.storage.part(&placed("album/b.bin.bwpart")), None);
    assert_eq!(done.completed_bytes, 40_000);
}

#[tokio::test(start_paused = true)]
async fn a_corrupt_piece_is_fetched_again_and_never_recorded_wrong() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::Hybrid);
    let script = Script {
        corrupt: vec![0, 2],
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &contents, script);

    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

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
async fn each_attempt_resumes_from_the_pieces_already_verified() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::V1);
    let script = Script {
        fail_after: Some(1),
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &contents, script);

    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    // 70,000 bytes in 16 KiB pieces: five pieces, one a session.
    assert_eq!(fixture.swarm.told(job.id).joins, 5);
    assert_eq!(
        fixture.storage.file(&placed("album/b.bin")),
        Some(contents[1].clone())
    );
}

#[tokio::test(start_paused = true)]
async fn a_paused_job_resumes_from_its_verified_pieces() {
    let fixture = SwarmFixture::start_with(
        Setup {
            settings: slow(),
            ..Setup::default()
        },
        Default::default(),
    )
    .await;
    let (builder, contents) = two_files(Version::V2);
    let script = Script {
        fail_after: Some(2),
        ..Script::default()
    };
    let bytes = fixture.seed(&builder, &contents, script);
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Waiting).await;

    fixture.engine.pause(job.id).await.unwrap();
    let paused = fixture.wait_for(job.id, |job| is_paused(job.state)).await;

    assert!(!fixture.swarm.told(job.id).is_live);
    let progress = fixture.state.torrent_progress(job.id).await.unwrap().unwrap();
    assert_eq!(progress.have.count(), 2);
    assert!(paused.completed_bytes > 0);
    fixture.engine.resume(job.id).await.unwrap();
    // The next session fails after two more pieces, the four on disk.
    fixture.wait_for(job.id, |job| job.state == State::Waiting).await;
    let progress = fixture.state.torrent_progress(job.id).await.unwrap().unwrap();
    assert_eq!(progress.have.count(), 4);
    assert_eq!(fixture.swarm.told(job.id).joins, 2);
}

#[tokio::test(start_paused = true)]
async fn pause_leaves_the_swarm_and_resume_joins_again() {
    let fixture = SwarmFixture::start().await;
    // A private torrent with no peers given stays in its swarm, idle.
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder.private(), &contents, Script::default());
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Active).await;
    let swarm = std::sync::Arc::clone(&fixture.swarm);
    fixture
        .watch()
        .until("the session joined", async || {
            let told = swarm.told(job.id);
            if told.is_live {
                Ok(())
            } else {
                Err(format!("{told:?}"))
            }
        })
        .await;

    fixture.engine.pause(job.id).await.unwrap();
    fixture.wait_for(job.id, |job| is_paused(job.state)).await;
    assert!(!fixture.swarm.told(job.id).is_live);

    fixture.engine.resume(job.id).await.unwrap();
    fixture.wait_for(job.id, |job| job.state == State::Active).await;
    fixture
        .watch()
        .until("the session joined again", async || {
            let told = swarm.told(job.id);
            if told.joins == 2 && told.is_live {
                Ok(())
            } else {
                Err(format!("{told:?}"))
            }
        })
        .await;
}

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
    assert!(fixture.storage.part(&placed("album/a.bin")).is_some());

    fixture.engine.remove(job.id, Data::KeepFinished).await.unwrap();

    assert_eq!(fixture.storage.part(&placed("album/a.bin")), None);
    assert_eq!(fixture.storage.part(&placed("album/b.bin")), None);
}

#[tokio::test(start_paused = true)]
async fn removing_a_finished_torrent_with_its_data_trashes_each_file_and_undo_brings_them_back() {
    let fixture = SwarmFixture::start().await;
    let (builder, contents) = two_files(Version::Hybrid);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let job = fixture.add(TorrentSource::File(bytes)).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    let removed = fixture.engine.remove(job.id, Data::Delete).await.unwrap();
    let removal = fixture
        .engine
        .keep_for_undo(removed.into_iter().collect())
        .unwrap();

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
        .watch()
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
