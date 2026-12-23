//! A checksum changed with `job.update` while the job runs applies to the
//! verification that follows (ARCHITECTURE §7.6), whenever it comes.

mod support;

use std::sync::Arc;

use bw_app::JobChange;
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, Digest};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::ports::VerifyPort;
use bw_testkit::fakes::{FNV1A_32, FNV1A_64, FnvVerifier};
use support::served::{Counting, Fixture, Served, Setup, UNIT, body, checksum, fnv};

async fn digest(algorithm: &Algorithm, bytes: &[u8]) -> Digest {
    let mut hasher = FnvVerifier::default().hasher(algorithm).await.expect("fnv");
    hasher.update(bytes);
    hasher.finish()
}

fn mine(algorithm: Algorithm, expected: &Digest) -> Checksum {
    Checksum::whole_file(algorithm, &expected.to_hex(), ChecksumOrigin::User).expect("valid")
}

async fn set_checksum(fixture: &Fixture, id: JobId, checksum: Checksum) {
    let change = JobChange {
        checksum: Some(Some(checksum)),
        ..JobChange::default()
    };
    fixture.engine.update_job(id, change).await.expect("update");
}

/// An engine whose verification of each download is held before its
/// first read, until the test releases it.
async fn holding_verification(protocol: Arc<Served>) -> Fixture {
    Fixture::start(Setup {
        hold_reads_from: 0,
        ..Setup::new(protocol)
    })
    .await
}

#[tokio::test(start_paused = true)]
async fn a_checksum_added_while_verifying_is_checked_before_the_file_is_placed() {
    let body = body(UNIT);
    let server = checksum(FNV1A_64.clone(), fnv(&body).await);
    let protocol = Arc::new(Served::new(body.clone(), vec![server]));
    let fixture = holding_verification(protocol.clone()).await;
    let id = fixture.add().await;
    fixture.until(id, |job| job.state == State::Verifying).await;
    fixture.held().await;

    let wrong = Digest::from_bytes(vec![0; 4]);
    set_checksum(&fixture, id, mine(FNV1A_32.clone(), &wrong)).await;
    fixture.reads.release();
    let failed = fixture.settled(id).await;

    let mismatch = Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    };
    assert_eq!(failed.state, State::Failed(mismatch));
    assert_eq!(
        fixture.storage.file(&fixture.target()),
        None,
        "the file was placed"
    );
    let user = failed
        .checksums
        .iter()
        .find(|checksum| checksum.origin == ChecksumOrigin::User);
    let actual = user.and_then(|checksum| checksum.actual.clone());
    assert_eq!(
        actual,
        Some(digest(&FNV1A_32, &body).await),
        "the user's checksum was dropped"
    );
}

#[tokio::test(start_paused = true)]
async fn a_checksum_corrected_while_verifying_places_the_file_without_a_restart() {
    let body = body(UNIT);
    let protocol = Arc::new(Served::new(body.clone(), Vec::new()));
    let fixture = holding_verification(protocol.clone()).await;
    let wrong = Digest::from_bytes(vec![0; 8]);
    let id = fixture.add_checked(Some(mine(FNV1A_64.clone(), &wrong))).await;
    fixture.until(id, |job| job.state == State::Verifying).await;
    fixture.held().await;

    set_checksum(&fixture, id, mine(FNV1A_64.clone(), &fnv(&body).await)).await;
    fixture.reads.release();
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(protocol.downloads(), 1, "the file was downloaded again");
    let [verified] = done.checksums.as_slice() else {
        panic!("one checksum: {:?}", done.checksums)
    };
    assert_eq!(verified.expected, fnv(&body).await);
    assert!(verified.is_verified(), "the corrected checksum is not verified");
}

#[tokio::test(start_paused = true)]
async fn a_checksum_in_another_algorithm_set_during_the_download_is_hashed_from_the_start() {
    let body = body(UNIT);
    let protocol = Arc::new(Served {
        gate_at: UNIT / 2,
        ..Served::new(body.clone(), Vec::new())
    });
    let verifier = Arc::new(Counting::default());
    let fixture = Fixture::start_verifying(Setup::new(protocol.clone()), verifier.clone()).await;
    let first = mine(FNV1A_64.clone(), &fnv(&body).await);
    let id = fixture.add_checked(Some(first)).await;
    let mut reached = protocol.reached.subscribe();
    reached.wait_for(|is_held| *is_held).await.expect("served");

    let second = digest(&FNV1A_32, &body).await;
    set_checksum(&fixture, id, mine(FNV1A_32.clone(), &second)).await;
    protocol.gate.send_replace(true);
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    let [verified] = done.checksums.as_slice() else {
        panic!("one checksum: {:?}", done.checksums)
    };
    assert_eq!(
        (&verified.algorithm, verified.actual.as_ref()),
        (&*FNV1A_32, Some(&second))
    );
    assert_eq!(
        *verifier.hashed.borrow(),
        UNIT,
        "the file was not hashed once with the new algorithm"
    );
}
