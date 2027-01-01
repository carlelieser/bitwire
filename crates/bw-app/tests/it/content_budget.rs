use std::sync::Arc;

use crate::support::served::{EndGates, Fixture, Served, Setup, UNIT, body, both_orders, checksum, fnv};
use bw_core::checksum::{ChecksumScope, Digest};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_testkit::fakes::{FNV1A_32, FNV1A_64};

fn mismatch() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    })
}

fn digested(len: u64, whole: Digest) -> Served {
    Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(len), vec![checksum(FNV1A_64.clone(), whole)])
    }
}

async fn failing_twice(order: &[u64]) {
    let connections = order.len();
    let len = 4 * UNIT * connections as u64;
    let protocol = Arc::new(Served {
        corrupt_downloads: 2,
        end_gates: EndGates::at(order),
        ..digested(len, fnv(&body(len)).await)
    });
    let setup = Setup {
        connections,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    assert!(protocol.end_gates.end_in(order).await, "{order:?}");

    let failed = fixture.settled(id).await;

    assert_eq!(failed.status.state, mismatch(), "checks ended in {order:?}");
    let tries = protocol.opens().iter().filter(|at| **at == 0).count();
    assert_eq!(
        tries, 2,
        "the first fetch and one more, on {connections} connections"
    );
    assert_eq!(protocol.probes(), 1, "the job retried the attempt");
    assert_eq!(fixture.storage.file(&fixture.target()), None);
    assert!(!failed.content.ignores_content_digest);
    let piece = failed.content.checksums.last().expect("the failed piece");
    assert_eq!(piece.scope, ChecksumScope::Range(0..4 * UNIT));
    assert!(
        piece.is_mismatch(),
        "the piece does not say what the bytes hashed to"
    );
}

#[tokio::test(start_paused = true)]
async fn a_range_failing_again_with_other_bytes_fails_the_job_on_one_connection() {
    failing_twice(&[0]).await;
}

#[tokio::test(start_paused = true)]
async fn a_range_failing_again_with_other_bytes_fails_the_job_on_two_connections() {
    for order in both_orders(0, 4 * UNIT) {
        failing_twice(&order).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_digest_the_same_bytes_fail_twice_is_ignored_and_the_file_verified() {
    let protocol = Arc::new(digested(4 * UNIT, fnv(&body(4 * UNIT)).await));
    protocol.wrong_content_at.lock().expect("wrong").extend([0, 0]);
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;

    let done = fixture.settled(id).await;

    assert_eq!(done.status.state, State::Complete);
    assert_eq!(protocol.opens(), [0, 0], "{done:?}");
    assert!(done.content.ignores_content_digest);
    assert!(
        done.content.checksums[0].is_verified(),
        "the whole-file check was dropped"
    );
    let piece = &done.content.checksums[1];
    assert_eq!(piece.scope, ChecksumScope::Range(0..4 * UNIT));
    assert!(
        piece.is_mismatch(),
        "the piece does not say what the bytes hashed to"
    );
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(4 * UNIT)[..]));
}

/// The file was bad, so the ignored digest may have been right.
#[tokio::test(start_paused = true)]
async fn a_whole_file_mismatch_restart_checks_content_digests_again() {
    let protocol = Arc::new(digested(4 * UNIT, Digest::from_bytes(vec![0; 8])));
    protocol.wrong_content_at.lock().expect("wrong").extend([0, 0]);
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;

    let failed = fixture.settled(id).await;

    assert_eq!(failed.status.state, mismatch());
    assert_eq!(failed.content.mismatch_restarts, 1);
    assert!(!failed.content.ignores_content_digest, "the ignore outlived the restart");
    assert!(
        failed
            .content.checksums
            .iter()
            .all(|checksum| checksum.scope == ChecksumScope::WholeFile),
        "the ignored piece outlived the restart"
    );
}

#[tokio::test(start_paused = true)]
async fn a_redownload_checks_content_digests_again() {
    let protocol = Arc::new(digested(4 * UNIT, Digest::from_bytes(vec![0; 8])));
    protocol.wrong_content_at.lock().expect("wrong").extend([0; 4]);
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;
    let failed = fixture.settled(id).await;
    assert_eq!(failed.status.state, mismatch());
    assert!(failed.content.ignores_content_digest);

    let again = fixture.engine.retry(id, true).await.expect("re-download");

    assert!(!again.content.ignores_content_digest);
    let pieces = again
        .content.checksums
        .iter()
        .filter(|checksum| checksum.scope != ChecksumScope::WholeFile);
    assert_eq!(pieces.count(), 0, "the piece outlived the re-download");
}

/// The whole file's digest sent for each range describes other bytes, so it
/// is not checked.
#[tokio::test(start_paused = true)]
async fn a_content_digest_of_part_that_equals_the_whole_file_digest_is_not_checked() {
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_64.clone()),
        is_digesting_as_whole_file: true,
        ..digested(8 * UNIT, fnv(&body(8 * UNIT)).await)
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    let done = fixture.settled(id).await;

    assert_eq!(done.status.state, State::Complete);
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(opens, [0, 4 * UNIT]);
    assert!(!done.content.ignores_content_digest);
}

#[tokio::test(start_paused = true)]
async fn a_retry_drops_the_failed_piece_and_checks_its_bytes_again() {
    let len = 4 * UNIT;
    let protocol = Arc::new(Served {
        corrupt_downloads: 2,
        ..digested(len, fnv(&body(len)).await)
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;
    assert_eq!(fixture.settled(id).await.status.state, mismatch());

    let again = fixture.engine.retry(id, false).await.expect("retry");
    assert_eq!(again.content.checksums.len(), 1, "the failed piece outlived the retry");
    let done = fixture.settled(id).await;

    assert_eq!(done.status.state, State::Complete);
    assert!(
        done.content.checksums
            .iter()
            .all(|checksum| checksum.scope == ChecksumScope::WholeFile)
    );
}

/// Without a whole-file checksum nothing would catch a bad copy served twice
/// alike, by a cache say.
#[tokio::test(start_paused = true)]
async fn a_digest_the_same_bytes_fail_twice_fails_a_job_without_a_whole_file_checksum() {
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(4 * UNIT), Vec::new())
    });
    protocol.wrong_content_at.lock().expect("wrong").extend([0, 0]);
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;

    let failed = fixture.settled(id).await;

    assert_eq!(failed.status.state, mismatch());
    assert!(!failed.content.ignores_content_digest);
    let piece = failed.content.checksums.last().expect("the failed piece");
    assert!(piece.is_mismatch(), "{failed:?}");
    assert_eq!(fixture.storage.file(&fixture.target()), None);
}

/// Stored before the bytes it lets through count, so an engine that crashes
/// then still knows the digest was overridden.
#[tokio::test(start_paused = true)]
async fn an_ignore_is_stored_before_the_bytes_it_lets_through_count() {
    let len = 8 * UNIT;
    let protocol = Arc::new(Served {
        gate_at: 6 * UNIT,
        ..digested(len, fnv(&body(len)).await)
    });
    protocol.wrong_content_at.lock().expect("wrong").extend([0, 0]);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    let counted = fixture.until(id, |job| job.content.completed_bytes >= 4 * UNIT).await;

    assert!(
        counted.content.ignores_content_digest,
        "bytes counted before the ignore was stored"
    );
    let piece = counted.content.checksums.last().expect("the ignored piece");
    assert_eq!(piece.scope, ChecksumScope::Range(0..4 * UNIT));
    protocol.gate.send_replace(true);
    assert_eq!(fixture.settled(id).await.status.state, State::Complete);
}
