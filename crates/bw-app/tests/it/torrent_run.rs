//! Running torrent jobs on the fake swarm (ARCHITECTURE §6.3): files laid
//! out below the job's name, progress as the verified-piece bitfield, and
//! pause and resume as for any job.

use std::sync::Arc;

use bw_app::{AppError, JobChange, NewTorrent, TorrentRefusal, TorrentSource};
use bw_core::job::State;
use bw_core::ports::StatePort;
use bw_core::torrent::FilePriority;
use bw_testkit::fakes::Script;
use bw_testkit::torrent::Version;

use crate::support::swarm::{SwarmFixture, is_paused, part_of, placed, slow, two_files};
use crate::support::{Setup, folder};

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
    assert_eq!(part_of(&fixture.storage, "album/b.bin").await, None);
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
async fn a_torrent_job_keeps_its_name_and_folder() {
    let fixture = SwarmFixture::start().await;
    fixture.hold_queue().await;
    let (builder, _) = two_files(Version::V1);
    let job = fixture.add(TorrentSource::File(Arc::new(builder.build()))).await;
    let renamed = JobChange {
        name: Some("other".to_owned()),
        ..JobChange::default()
    };
    let moved = JobChange {
        directory: Some(folder().join("elsewhere")),
        ..JobChange::default()
    };

    for change in [renamed, moved] {
        let refused = fixture.engine.update_job(job.id, change).await;
        assert_eq!(refused, Err(AppError::Torrent(TorrentRefusal::PlaceFixed)));
    }
    let kept = fixture.engine.job(job.id).await.expect("job");
    assert_eq!((kept.name, kept.directory), (job.name, job.directory));
}
