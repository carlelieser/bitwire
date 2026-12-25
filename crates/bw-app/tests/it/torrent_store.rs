//! What a torrent attempt checks before it joins (ARCHITECTURE §6.3,
//! A-89, A-92): the record against its torrent, the part store against
//! the pieces the record calls verified, and the parts a file keeps.

use bw_app::{NewTorrent, TorrentSource};
use bw_core::job::{JobErrorKind, State};
use bw_core::path::TargetPath;
use bw_core::ports::{JobRecord, Preallocate, StatePort, StateWrite, StoragePort};
use bw_core::torrent::FilePriority;
use bw_testkit::fakes::Script;
use bw_testkit::torrent::Version;
use bytes::Bytes;

use crate::support::swarm::{SwarmFixture, part_of, placed, two_files};

/// Piece 2 holds the end of `a.bin` and the start of `b.bin`.
const SHARED_PIECE: u32 = 2;

/// A held job of the two-file torrent with `b.bin` skipped, so piece 2's
/// bytes of `b.bin` go to the part store.
async fn held_with_b_skipped(fixture: &SwarmFixture) -> (JobRecord, Vec<Vec<u8>>) {
    fixture.hold_queue().await;
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    let new = NewTorrent {
        priorities: Some(vec![FilePriority::Normal, FilePriority::Skip]),
        ..NewTorrent::new(TorrentSource::File(bytes))
    };
    (fixture.add_new(new).await, contents)
}

async fn run_queue(fixture: &SwarmFixture) {
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("queue runs");
}

fn store() -> TargetPath {
    TargetPath::new(placed("album.parts")).expect("absolute")
}

fn failed_kind(job: &JobRecord) -> Option<JobErrorKind> {
    match job.state {
        State::Failed(failure) => Some(failure.kind),
        _ => None,
    }
}

#[tokio::test(start_paused = true)]
async fn the_part_store_is_created_new_with_its_header_before_any_write() {
    let fixture = SwarmFixture::start().await;
    let (job, contents) = held_with_b_skipped(&fixture).await;

    run_queue(&fixture).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    let store_path = store().as_path().to_owned();
    let ops = fixture.storage.ops();
    let first = ops
        .iter()
        .find(|op| op.path == store_path)
        .expect("the store was touched");
    assert_eq!((first.operation, first.outcome), ("create_part", Ok(())));
    assert_eq!(
        fixture.storage.file(&placed("album/a.bin")),
        Some(contents[0].clone())
    );
}

#[tokio::test(start_paused = true)]
async fn a_missing_store_while_its_piece_is_verified_fails_the_job_as_internal() {
    let fixture = SwarmFixture::start().await;
    let (job, _) = held_with_b_skipped(&fixture).await;
    let mut progress = fixture
        .state
        .torrent_progress(job.id)
        .await
        .unwrap()
        .expect("progress");
    progress.have.insert(SHARED_PIECE);
    let write = StateWrite::PutTorrentProgress {
        job: job.id,
        progress: Box::new(progress),
    };
    fixture.state.commit(vec![write]).await.expect("stored");

    run_queue(&fixture).await;
    let failed = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    assert_eq!(failed_kind(&failed), Some(JobErrorKind::Internal), "{failed:?}");
    assert_eq!(fixture.swarm.told(job.id).joins, 0);
}

#[tokio::test(start_paused = true)]
async fn a_store_left_torn_before_anything_verified_is_adopted_and_the_job_runs() {
    let fixture = SwarmFixture::start().await;
    let (job, contents) = held_with_b_skipped(&fixture).await;
    // A crash during the store's creation left three bytes of its header.
    let storage = fixture.storage.as_ref();
    let torn = storage
        .prepare(&store(), None, Preallocate::None)
        .await
        .expect("prepare");
    storage
        .write_at(&torn, 0, Bytes::from_static(b"BWP"))
        .await
        .expect("write");
    storage.close(torn).await.expect("close");

    run_queue(&fixture).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    assert_eq!(
        fixture.storage.file(&placed("album/a.bin")),
        Some(contents[0].clone())
    );
}

#[tokio::test(start_paused = true)]
async fn a_record_that_does_not_fit_its_torrent_fails_as_internal_before_joining() {
    let fixture = SwarmFixture::start().await;
    let (job, _) = held_with_b_skipped(&fixture).await;
    let write = StateWrite::PutTorrentPriorities {
        job: job.id,
        priorities: vec![FilePriority::Normal],
    };
    fixture.state.commit(vec![write]).await.expect("stored");

    run_queue(&fixture).await;
    let failed = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    assert_eq!(failed_kind(&failed), Some(JobErrorKind::Internal), "{failed:?}");
    assert_eq!(fixture.swarm.told(job.id).joins, 0);
}

#[tokio::test(start_paused = true)]
async fn a_skipped_file_keeps_the_part_it_has_and_needs_no_store() {
    let fixture = SwarmFixture::start().await;
    let (job, contents) = held_with_b_skipped(&fixture).await;
    // `b.bin` was selected in an earlier attempt and has a part.
    let storage = fixture.storage.as_ref();
    let target = TargetPath::new(placed("album/b.bin")).expect("absolute");
    let part = storage
        .prepare(&target, None, Preallocate::None)
        .await
        .expect("prepare");
    storage.close(part).await.expect("close");

    run_queue(&fixture).await;
    fixture.wait_for(job.id, |job| job.state == State::Complete).await;

    assert_eq!(
        part_of(&fixture.storage, "album.parts").await,
        None,
        "a store was made"
    );
    assert!(
        part_of(&fixture.storage, "album/b.bin").await.is_some(),
        "the part went"
    );
    assert_eq!(fixture.storage.file(&placed("album/b.bin")), None);
    assert_eq!(
        fixture.storage.file(&placed("album/a.bin")),
        Some(contents[0].clone())
    );
}
