//! Checksum verification (F-4.1, ARCHITECTURE §7.6): a file is placed only
//! when its digests match; a mismatch downloads it again once, then fails
//! the job and keeps the part.

mod support;

use std::sync::Arc;

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, Digest};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::log::LogEvent;
use bw_core::path::TargetPath;
use bw_core::ports::{DomainEvent, Preallocate, StatePort, StoragePort};
use bw_testkit::fakes::{FNV1A_64, MemoryState};
use support::served::{Counting, Fixture, MIB, Served, Setup, body, checksum, fnv, storage};
use support::{idle, within};

#[tokio::test(start_paused = true)]
async fn a_segmented_download_matching_its_digest_is_placed_and_marked_verified() {
    let body = body(4 * MIB);
    let expected = fnv(&body).await;
    let protocol = Arc::new(Served::new(
        body.clone(),
        vec![checksum(FNV1A_64.clone(), expected.clone())],
    ));
    let fixture = Fixture::start(Setup {
        connections: 8,
        ..Setup::new(protocol)
    })
    .await;

    let id = fixture.add().await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(fixture.storage.file(&fixture.target()), Some(body.to_vec()));
    let [verified] = done.checksums.as_slice() else {
        panic!("one checksum: {:?}", done.checksums)
    };
    assert_eq!(verified.actual.as_ref(), Some(&expected));
    assert!(verified.is_verified(), "no verification time");
}

#[tokio::test(start_paused = true)]
async fn verifying_reports_the_bytes_hashed_up_to_the_whole_file() {
    let body = body(MIB);
    let protocol = Arc::new(Served::new(
        body.clone(),
        vec![checksum(FNV1A_64.clone(), fnv(&body).await)],
    ));
    let fixture = Fixture::start(Setup::new(protocol)).await;

    let id = fixture.add().await;
    fixture.settled(id).await;

    let seen = fixture.events.seen.lock().expect("events").clone();
    let mut verified = seen.iter().filter_map(|event| match event {
        DomainEvent::JobProgress { verified_bytes, .. } => *verified_bytes,
        _ => None,
    });
    assert_eq!(verified.next_back(), Some(MIB));
}

/// The first mismatch logged as a restart, the second as the failure.
async fn assert_logs_one_restart_then_the_failure(fixture: &Fixture, id: JobId, message: &str) {
    let log = fixture.engine.log(id, None).await.expect("log");
    let events: Vec<_> = log.entries.into_iter().map(|logged| logged.entry.event).collect();
    let restart = LogEvent::ChecksumMismatch {
        algorithm: "fnv1a64".to_owned(),
    };
    let restarts = events.iter().filter(|event| **event == restart).count();
    assert_eq!(restarts, 1, "{events:?}");
    let is_mismatch = matches!(
        events.last(),
        Some(LogEvent::Failed { error: JobErrorKind::ChecksumMismatch, message: Some(text), .. }) if text == message
    );
    assert!(is_mismatch, "{events:?}");
}

#[tokio::test(start_paused = true)]
async fn a_wrong_digest_downloads_again_once_then_fails_and_keeps_the_part() {
    let body = body(MIB);
    let wrong = Digest::from_bytes(vec![0; 8]);
    // A second restart would probe again and find the link expired.
    let protocol = Arc::new(Served {
        expires_after: 2,
        ..Served::new(body.clone(), vec![checksum(FNV1A_64.clone(), wrong)])
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;

    let id = fixture.add().await;
    let failed = fixture.settled(id).await;

    let mismatch = Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    };
    assert_eq!(failed.state, State::Failed(mismatch));
    assert_eq!(protocol.downloads(), 2, "one automatic restart");
    assert_eq!(
        fixture.storage.file(&fixture.target()),
        None,
        "a file at the final path"
    );
    assert_eq!(failed.checksums[0].actual, Some(fnv(&body).await));
    let message = failed.error_message.unwrap_or_default();
    assert!(
        message.contains(&fnv(&body).await.to_hex()),
        "message {message:?}"
    );
    assert_logs_one_restart_then_the_failure(&fixture, id, &message).await;
    let target = TargetPath::new(fixture.target()).expect("absolute");
    let part = fixture
        .storage
        .prepare(&target, None, Preallocate::None)
        .await
        .expect("part");
    let kept = fixture.storage.read_at(&part, 0..MIB).await.expect("part bytes");
    assert_eq!(kept, body, "the part was not kept");
}

#[tokio::test(start_paused = true)]
async fn a_corrupted_download_is_replaced_by_the_automatic_restart() {
    let body = body(MIB);
    let protocol = Arc::new(Served {
        corrupt_downloads: 1,
        ..Served::new(body.clone(), vec![checksum(FNV1A_64.clone(), fnv(&body).await)])
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;

    let id = fixture.add().await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(protocol.downloads(), 2);
    assert_eq!(fixture.storage.file(&fixture.target()), Some(body.to_vec()));
}

#[tokio::test(start_paused = true)]
async fn a_checksum_no_verifier_computes_is_not_enforced() {
    let body = body(MIB);
    let unknown = checksum(Algorithm::from_name("xxh3"), Digest::from_bytes(vec![1; 8]));
    let protocol = Arc::new(Served::new(body.clone(), vec![unknown]));
    let fixture = Fixture::start(Setup::new(protocol)).await;

    let id = fixture.add().await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(done.checksums[0].actual, None);
    assert!(!done.checksums[0].is_verified());
}

#[tokio::test(start_paused = true)]
async fn a_download_resumed_by_a_new_engine_is_verified_from_its_first_byte() {
    let body = body(2 * MIB);
    let digests = vec![checksum(FNV1A_64.clone(), fnv(&body).await)];
    let (state, storage) = (Arc::new(MemoryState::default()), storage());
    let held = Arc::new(Served {
        gate_at: MIB,
        ..Served::new(body.clone(), digests.clone())
    });
    let first = Fixture::start(Setup {
        state: state.clone(),
        storage: storage.clone(),
        ..Setup::new(held.clone())
    })
    .await;
    let id = first.add().await;
    let mut reached = held.reached.subscribe();
    reached.wait_for(|is_held| *is_held).await.expect("served");
    first.engine.stop().await;
    let stopped = state.job(id).await.expect("stored").expect("kept");
    assert_eq!(stopped.completed_bytes, MIB, "the stop kept its progress");

    let open = Arc::new(Served::new(body.clone(), digests));
    let second = Fixture::start(Setup {
        state,
        storage,
        ..Setup::new(open.clone())
    })
    .await;
    let done = second.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(open.downloads(), 0, "the resumed download started over");
    assert!(done.checksums[0].is_verified());
}

#[tokio::test(start_paused = true)]
async fn bytes_written_in_order_are_hashed_before_the_download_ends() {
    let body = body(8 * MIB);
    // Held past the first 4 MiB the verifier reads at a time.
    let protocol = Arc::new(Served {
        gate_at: 6 * MIB,
        ..Served::new(body.clone(), vec![checksum(FNV1A_64.clone(), fnv(&body).await)])
    });
    let verifier = Arc::new(Counting::default());
    let fixture = Fixture::start_verifying(Setup::new(protocol.clone()), verifier.clone()).await;
    let id = fixture.add().await;

    let mut reached = protocol.reached.subscribe();
    let held = within(reached.wait_for(|is_held| *is_held)).await;
    assert!(held.is_some(), "the download never reached the gate");
    drop(held);
    // Hashing runs on blocking threads, which keep paused time from moving.
    idle().await;
    let before_the_end = *verifier.hashed.borrow();
    protocol.gate.send_replace(true);
    let done = fixture.settled(id).await;

    assert_eq!(
        before_the_end,
        4 * MIB,
        "the whole chunk written before the gate was not hashed during the download"
    );
    assert_eq!(done.state, State::Complete);
    assert_eq!(
        *verifier.hashed.borrow(),
        8 * MIB,
        "a byte was hashed twice or not at all"
    );
}

#[tokio::test(start_paused = true)]
async fn a_re_download_forgets_what_verifying_found_and_may_restart_again() {
    let body = body(MIB);
    let wrong = Digest::from_bytes(vec![0; 8]);
    let protocol = Arc::new(Served {
        expires_after: 4,
        ..Served::new(body, vec![checksum(FNV1A_64.clone(), wrong)])
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;
    fixture.settled(id).await;

    let restarted = fixture.engine.retry(id, true).await.expect("retry");
    let failed = fixture.settled(id).await;

    assert_eq!(restarted.checksums[0].actual, None);
    let mismatch = Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    };
    assert_eq!(failed.state, State::Failed(mismatch));
    assert_eq!(protocol.downloads(), 4, "the second attempt restarted once too");
}

#[tokio::test(start_paused = true)]
async fn a_verifier_that_makes_no_hasher_fails_the_job_instead_of_skipping_the_check() {
    let body = body(MIB);
    let protocol = Arc::new(Served::new(
        body.clone(),
        vec![checksum(FNV1A_64.clone(), fnv(&body).await)],
    ));
    let faulty = Arc::new(Counting {
        is_faulty: true,
        ..Counting::default()
    });
    let fixture = Fixture::start_verifying(Setup::new(protocol), faulty).await;

    let id = fixture.add().await;
    let failed = fixture.settled(id).await;

    let fault = Failure {
        kind: JobErrorKind::PluginFault,
        failed_step: None,
    };
    assert_eq!(failed.state, State::Failed(fault));
    assert_eq!(
        fixture.storage.file(&fixture.target()),
        None,
        "the file was placed unchecked"
    );
    let message = failed.error_message.unwrap_or_default();
    assert!(message.contains("fnv1a64"), "message {message:?}");
}

#[tokio::test(start_paused = true)]
async fn checkpoints_during_a_download_leave_its_checksums_alone() {
    let body = body(4 * MIB);
    let protocol = Arc::new(Served::new(body.clone(), Vec::new()));
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start(Setup {
        state: state.clone(),
        ..Setup::new(protocol)
    })
    .await;
    let mine = Checksum::whole_file(FNV1A_64.clone(), &fnv(&body).await.to_hex(), ChecksumOrigin::User);

    let id = fixture.add_checked(Some(mine.expect("valid"))).await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(
        state.checksum_writes(),
        2,
        "checksums were written other than when added and when verified"
    );
}
