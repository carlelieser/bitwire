//! Verification of downloads of every shape (F-4.1, ARCHITECTURE §7.6):
//! with the user's and the server's checksums together, of an empty file,
//! of a file whose size the server does not say, and of one brought back
//! by undoing its removal.

mod support;

use std::sync::Arc;

use bw_app::Data;
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, Digest};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::ports::VerifyPort;
use bw_testkit::fakes::{FNV1A_32, FNV1A_64, FnvVerifier};
use support::served::{Fixture, Served, Setup, UNIT, body, checksum, fnv};

async fn digest(algorithm: &Algorithm, bytes: &[u8]) -> Digest {
    let mut hasher = FnvVerifier::default().hasher(algorithm).await.expect("fnv");
    hasher.update(bytes);
    hasher.finish()
}

fn mine(expected: &Digest) -> Checksum {
    Checksum::whole_file(FNV1A_32.clone(), &expected.to_hex(), ChecksumOrigin::User).expect("valid")
}

#[tokio::test(start_paused = true)]
async fn the_users_checksum_and_the_servers_are_both_verified() {
    let body = body(UNIT);
    let server = checksum(FNV1A_64.clone(), fnv(&body).await);
    let protocol = Arc::new(Served::new(body.clone(), vec![server]));
    let fixture = Fixture::start(Setup::new(protocol)).await;

    let id = fixture
        .add_checked(Some(mine(&digest(&FNV1A_32, &body).await)))
        .await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    let origins: Vec<_> = done.checksums.iter().map(|checksum| checksum.origin).collect();
    assert_eq!(origins, [ChecksumOrigin::User, ChecksumOrigin::Header]);
    assert!(
        done.checksums.iter().all(Checksum::is_verified),
        "{:?}",
        done.checksums
    );
}

#[tokio::test(start_paused = true)]
async fn a_right_checksum_from_the_user_does_not_excuse_a_wrong_one_from_the_server() {
    let body = body(UNIT);
    let wrong = checksum(FNV1A_64.clone(), Digest::from_bytes(vec![0; 8]));
    let protocol = Arc::new(Served {
        expires_after: 2,
        ..Served::new(body.clone(), vec![wrong])
    });
    let fixture = Fixture::start(Setup::new(protocol)).await;

    let id = fixture
        .add_checked(Some(mine(&digest(&FNV1A_32, &body).await)))
        .await;
    let failed = fixture.settled(id).await;

    let mismatch = Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    };
    assert_eq!(failed.state, State::Failed(mismatch));
    assert_eq!(fixture.storage.file(&fixture.target()), None);
}

#[tokio::test(start_paused = true)]
async fn an_empty_file_is_verified_against_the_digest_of_no_bytes() {
    let empty = body(0);
    let protocol = Arc::new(Served::new(
        empty.clone(),
        vec![checksum(FNV1A_64.clone(), fnv(&empty).await)],
    ));
    let fixture = Fixture::start(Setup::new(protocol)).await;

    let id = fixture.add().await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(fixture.storage.file(&fixture.target()), Some(Vec::new()));
    assert_eq!(done.checksums[0].actual, Some(fnv(&empty).await));
    assert!(done.checksums[0].is_verified());
}

#[tokio::test(start_paused = true)]
async fn an_empty_file_with_a_wrong_digest_is_not_placed() {
    let protocol = Arc::new(Served {
        expires_after: 2,
        ..Served::new(
            body(0),
            vec![checksum(FNV1A_64.clone(), Digest::from_bytes(vec![1; 8]))],
        )
    });
    let fixture = Fixture::start(Setup::new(protocol)).await;

    let id = fixture.add().await;
    let failed = fixture.settled(id).await;

    assert!(matches!(failed.state, State::Failed(_)), "{:?}", failed.state);
    assert_eq!(fixture.storage.file(&fixture.target()), None);
}

#[tokio::test(start_paused = true)]
async fn a_file_of_unknown_size_is_verified_once_it_ends() {
    let body = body(3 * UNIT);
    let protocol = Arc::new(Served {
        is_size_known: false,
        ..Served::new(body.clone(), vec![checksum(FNV1A_64.clone(), fnv(&body).await)])
    });
    let fixture = Fixture::start(Setup::new(protocol)).await;

    let id = fixture.add().await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(fixture.storage.file(&fixture.target()), Some(body.to_vec()));
    assert_eq!(done.checksums[0].actual, Some(fnv(&body).await));
    assert!(done.checksums[0].is_verified());
}

#[tokio::test(start_paused = true)]
async fn an_undone_removal_brings_the_checksums_back() {
    let body = body(UNIT);
    let protocol = Arc::new(Served::new(body.clone(), Vec::new()));
    let fixture = Fixture::start(Setup::new(protocol)).await;
    let id = fixture
        .add_checked(Some(mine(&digest(&FNV1A_32, &body).await)))
        .await;
    let done = fixture.settled(id).await;

    let engine = &fixture.engine;
    let removed = engine.remove(id, Data::Keep).await.expect("remove");
    let removal = engine.keep_for_undo(removed.into_iter().collect()).expect("kept");
    engine.restore(removal).await.expect("restore");

    let back = engine.job(id).await.expect("restored");
    assert_eq!(back.checksums, done.checksums, "the checksums did not come back");
}
