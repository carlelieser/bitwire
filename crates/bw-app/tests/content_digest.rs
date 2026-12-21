//! Each response that gives a digest of its content is checked when it
//! ends (ARCHITECTURE §7.6): a range that fails is fetched again alone, at
//! once, and its blocks show as failed until it is written again. A range
//! that fails again with other bytes fails the job with
//! `checksum_mismatch`, and no file takes the final name.

mod support;

use std::sync::Arc;

use bw_core::checksum::{Checksum, ChecksumScope};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_testkit::fakes::{FNV1A_32, FNV1A_64};
use support::served::{Fixture, Served, Setup, UNIT, body, checksum, fnv, storage};
use support::within;

fn mismatch() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    })
}

/// Serves `len` bytes whose streams give an FNV-1a 32 content digest, and
/// whose probe gives the FNV-1a 64 digest of the whole body.
async fn digested(len: u64) -> Served {
    let whole = fnv(&body(len)).await;
    Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(len), vec![checksum(FNV1A_64.clone(), whole)])
    }
}

async fn failed_blocks(fixture: &Fixture, id: JobId) -> Vec<std::ops::Range<u64>> {
    fixture.engine.segments(id).await.expect("segments").failed
}

#[tokio::test(start_paused = true)]
async fn a_range_failing_its_content_digest_is_fetched_again_alone() {
    let protocol = Arc::new(digested(4 * UNIT).await);
    protocol.wrong_content_at.lock().expect("wrong").push(2 * UNIT);
    let setup = Setup {
        connections: 4,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;

    let id = fixture.add().await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(
        opens,
        [0, UNIT, 2 * UNIT, 2 * UNIT, 3 * UNIT],
        "only the bad range again"
    );
    assert!(done.checksums[0].is_verified(), "the whole file still verified");
    assert!(failed_blocks(&fixture, id).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_range_that_keeps_failing_fails_the_job_and_shows_its_blocks() {
    let protocol = Arc::new(digested(2 * UNIT).await);
    protocol.bad_bytes_at.lock().expect("bad").extend([UNIT; 2]);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;

    let id = fixture.add().await;
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch());
    assert_eq!(failed_blocks(&fixture, id).await, vec![(UNIT..2 * UNIT)]);
    assert_eq!(
        fixture.storage.file(&fixture.target()),
        None,
        "the file was placed"
    );
    let tries = protocol.opens().iter().filter(|at| **at == UNIT).count();
    assert_eq!(tries, 2, "the first try and one more");
}

#[tokio::test(start_paused = true)]
async fn failed_blocks_outlast_a_restart_and_a_retry_fetches_only_them() {
    let protocol = Arc::new(digested(2 * UNIT).await);
    protocol.bad_bytes_at.lock().expect("bad").extend([UNIT; 2]);
    let (state, storage) = (Arc::default(), storage());
    let setup = |protocol: &Arc<Served>| Setup {
        state: Arc::clone(&state),
        storage: Arc::clone(&storage),
        connections: 2,
        ..Setup::new(Arc::clone(protocol))
    };
    let first = Fixture::start(setup(&protocol)).await;
    let id = first.add().await;
    assert_eq!(first.settled(id).await.state, mismatch());
    first.engine.stop().await;
    let again = Fixture::start(setup(&protocol)).await;
    assert_eq!(
        failed_blocks(&again, id).await,
        vec![(UNIT..2 * UNIT)],
        "kept across the restart"
    );
    let opened_before = protocol.opens().len();

    again.engine.retry(id, false).await.expect("retry");
    let done = again.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(
        protocol.opens()[opened_before..],
        [UNIT],
        "the failed range alone"
    );
    let placed = again.storage.file(&again.target());
    assert_eq!(placed.as_deref(), Some(&body(2 * UNIT)[..]));
}

#[tokio::test(start_paused = true)]
async fn a_redownload_forgets_the_failed_blocks() {
    let protocol = Arc::new(digested(2 * UNIT).await);
    protocol.bad_bytes_at.lock().expect("bad").extend([UNIT; 2]);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    assert_eq!(fixture.settled(id).await.state, mismatch());

    fixture.engine.retry(id, true).await.expect("re-download");

    assert!(failed_blocks(&fixture, id).await.is_empty());
    assert_eq!(fixture.settled(id).await.state, State::Complete);
}

/// The first range fails its digest, and its second fetch is held.
#[tokio::test(start_paused = true)]
async fn a_job_paused_while_a_failed_range_is_fetched_again_resumes_to_a_verified_file() {
    let protocol = Arc::new(Served {
        gate_at: UNIT / 2,
        gate_downloads_from: 1,
        ..digested(2 * UNIT).await
    });
    protocol.wrong_content_at.lock().expect("wrong").push(0);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());
    let mut count = fixture.events.count.subscribe();
    let rejected = within(async {
        while failed_blocks(&fixture, id).await.is_empty() {
            count.changed().await.expect("the engine publishes");
        }
    });
    assert!(rejected.await.is_some(), "the first range was never rejected");

    fixture.engine.pause(id).await.expect("pause");
    protocol.gate.send_replace(true);
    fixture.engine.resume(id).await.expect("resume");
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert!(done.checksums[0].is_verified());
    assert_eq!(done.mismatch_restarts, 0);
}

/// The first range has no content digest and drops a hundred bytes into
/// its second block; its retry starts there and fails its digest, while the
/// next range is held. Only the retried bytes are fetched again: the
/// rejection does not reach back to the block's start.
#[tokio::test(start_paused = true)]
async fn a_rejection_that_starts_mid_block_fetches_again_only_its_own_bytes() {
    let cut = UNIT + 100;
    let protocol = Arc::new(Served {
        undigested_before: 1,
        fail_at: cut,
        gate_at: 6 * UNIT,
        ..digested(8 * UNIT).await
    });
    protocol.wrong_content_at.lock().expect("wrong").push(cut);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    fixture.until(id, |job| job.completed_bytes == 4 * UNIT).await;

    protocol.gate.send_replace(true);
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(opens, [0, cut, cut, 4 * UNIT]);
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(8 * UNIT)[..]));
}

/// The server gives no length, so its body cannot be asked for in pieces:
/// the digest of the whole body is a checksum of the whole file. It is kept
/// on the job before the first byte counts, its bytes count as they arrive,
/// and the file fails it when it verifies and is fetched again once.
#[tokio::test(start_paused = true)]
async fn the_digest_of_a_body_that_cannot_be_asked_for_in_pieces_checks_the_whole_file() {
    let protocol = Arc::new(Served {
        is_size_known: false,
        corrupt_downloads: 1,
        gate_at: UNIT,
        ..digested(2 * UNIT).await
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());

    let held = fixture.engine.job(id).await.expect("job");
    let is_kept = held
        .checksums
        .iter()
        .any(|checksum| checksum.algorithm == *FNV1A_32 && checksum.scope == ChecksumScope::WholeFile);
    assert!(is_kept, "bytes count before their digest was kept: {held:?}");

    protocol.gate.send_replace(true);
    let done = fixture.settled(id).await;
    assert_eq!(done.state, State::Complete);
    assert_eq!(done.mismatch_restarts, 1, "the bad file was not fetched again");
    assert!(done.checksums.iter().all(Checksum::is_verified));
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(2 * UNIT)[..]));
}
