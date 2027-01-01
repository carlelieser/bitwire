use std::sync::Arc;

use crate::support::served::{
    EndGates, Fixture, Served, Setup, UNIT, body, both_orders, checksum, fnv, storage,
};
use crate::support::within;
use bw_core::checksum::{Checksum, ChecksumScope};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_testkit::fakes::{FNV1A_32, FNV1A_64};

fn mismatch() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    })
}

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
    let starts = [0, UNIT, 2 * UNIT, 3 * UNIT];
    for order in [[2 * UNIT, 0, UNIT, 3 * UNIT], [0, UNIT, 3 * UNIT, 2 * UNIT]] {
        let protocol = Arc::new(Served {
            end_gates: EndGates::at(&starts),
            ..digested(4 * UNIT).await
        });
        protocol.wrong_content_at.lock().expect("wrong").push(2 * UNIT);
        let setup = Setup {
            connections: 4,
            ..Setup::new(protocol.clone())
        };
        let fixture = Fixture::start(setup).await;

        let id = fixture.add().await;
        assert!(protocol.end_gates.end_in(&order).await, "{order:?}");
        let done = fixture.settled(id).await;

        assert_eq!(done.status.state, State::Complete);
        let mut opens = protocol.opens();
        opens.sort_unstable();
        let again = [0, UNIT, 2 * UNIT, 2 * UNIT, 3 * UNIT];
        assert_eq!(opens, again, "only the bad range again, in {order:?}");
        assert!(done.content.checksums[0].is_verified(), "the whole file still verified");
        assert!(failed_blocks(&fixture, id).await.is_empty());
    }
}

async fn failing_second_range(order: [u64; 2]) -> (Arc<Served>, Fixture, JobId) {
    let protocol = Arc::new(Served {
        end_gates: EndGates::at(&[0, UNIT]),
        ..digested(2 * UNIT).await
    });
    protocol.bad_bytes_at.lock().expect("bad").extend([UNIT; 2]);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    assert!(protocol.end_gates.end_in(&order).await, "{order:?}");
    (protocol, fixture, id)
}

#[tokio::test(start_paused = true)]
async fn a_range_that_keeps_failing_fails_the_job_and_shows_its_blocks() {
    for order in both_orders(0, UNIT) {
        let (protocol, fixture, id) = failing_second_range(order).await;

        let failed = fixture.settled(id).await;

        assert_eq!(failed.status.state, mismatch(), "{order:?}");
        assert_eq!(failed_blocks(&fixture, id).await, vec![(UNIT..2 * UNIT)]);
        let placed = fixture.storage.file(&fixture.target());
        assert_eq!(placed, None, "the file was placed");
        let tries = protocol.opens().iter().filter(|at| **at == UNIT).count();
        assert_eq!(tries, 2, "the first try and one more");
    }
}

/// No byte counts before its check passes, so a retry also fetches a range
/// whose check was still open.
#[tokio::test(start_paused = true)]
async fn failed_blocks_outlast_a_restart_and_a_retry_fetches_what_passed_no_check() {
    let failed_range_alone: &[u64] = &[UNIT];
    let both: &[u64] = &[0, UNIT];
    for (order, refetched) in [([0, UNIT], failed_range_alone), ([UNIT, 0], both)] {
        restart_after_failed_blocks(order, refetched).await;
    }
}

async fn restart_after_failed_blocks(order: [u64; 2], refetched: &[u64]) {
    let protocol = Arc::new(Served {
        end_gates: EndGates::at(&[0, UNIT]),
        ..digested(2 * UNIT).await
    });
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
    assert!(protocol.end_gates.end_in(&order).await, "{order:?}");
    assert_eq!(first.settled(id).await.status.state, mismatch());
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

    assert_eq!(done.status.state, State::Complete);
    let mut opened = protocol.opens()[opened_before..].to_vec();
    opened.sort_unstable();
    assert_eq!(opened, refetched, "checks ended in {order:?}");
    let placed = again.storage.file(&again.target());
    assert_eq!(placed.as_deref(), Some(&body(2 * UNIT)[..]));
}

#[tokio::test(start_paused = true)]
async fn a_redownload_forgets_the_failed_blocks() {
    for order in both_orders(0, UNIT) {
        let (_, fixture, id) = failing_second_range(order).await;
        assert_eq!(fixture.settled(id).await.status.state, mismatch(), "{order:?}");

        fixture.engine.retry(id, true).await.expect("re-download");

        assert!(failed_blocks(&fixture, id).await.is_empty());
        assert_eq!(fixture.settled(id).await.status.state, State::Complete);
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_paused_while_a_failed_range_is_fetched_again_resumes_to_a_verified_file() {
    for order in both_orders(0, UNIT) {
        paused_while_fetched_again(order).await;
    }
}

async fn paused_while_fetched_again(order: [u64; 2]) {
    let protocol = Arc::new(Served {
        gate_at: UNIT / 2,
        gate_downloads_from: 1,
        end_gates: EndGates::at(&[0, UNIT]),
        ..digested(2 * UNIT).await
    });
    protocol.wrong_content_at.lock().expect("wrong").push(0);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    assert!(protocol.end_gates.end_in(&order).await, "{order:?}");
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

    assert_eq!(done.status.state, State::Complete);
    assert!(done.content.checksums[0].is_verified());
    assert_eq!(done.content.mismatch_restarts, 0);
}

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
    fixture.until(id, |job| job.content.completed_bytes == 4 * UNIT).await;

    protocol.gate.send_replace(true);
    let done = fixture.settled(id).await;

    assert_eq!(done.status.state, State::Complete);
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(opens, [0, cut, cut, 4 * UNIT]);
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(8 * UNIT)[..]));
}

/// With no length the body cannot be asked for in pieces, so its digest is a
/// checksum of the whole file.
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
        .content.checksums
        .iter()
        .any(|checksum| checksum.algorithm == *FNV1A_32 && checksum.scope == ChecksumScope::WholeFile);
    assert!(is_kept, "bytes count before their digest was kept: {held:?}");

    protocol.gate.send_replace(true);
    let done = fixture.settled(id).await;
    assert_eq!(done.status.state, State::Complete);
    assert_eq!(done.content.mismatch_restarts, 1, "the bad file was not fetched again");
    assert!(done.content.checksums.iter().all(Checksum::is_verified));
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(2 * UNIT)[..]));
}
