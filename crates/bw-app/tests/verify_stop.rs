//! Stopping a job while it verifies (ARCHITECTURE §7.6): pause and remove
//! are heard however far hashing is behind, and verifying reports how far
//! it got from where it starts.

mod support;

use std::sync::Arc;

use bw_app::Data;
use bw_core::job::State;
use bw_testkit::fakes::FNV1A_64;
use support::served::{Fixture, MIB, Served, Setup, body, checksum, fnv, stopped_at};
use support::{idle, within};

/// A 12 MiB job that a first engine stopped at 8 MiB, resumed by a second
/// engine whose reads of the part from 4 MiB on wait for the test. The
/// hashing that catches up during the transfer is held at its second chunk
/// before the transfer ends, so it is still behind once the job verifies.
async fn held_catching_up() -> (Fixture, bw_core::ids::JobId) {
    let body = body(12 * MIB);
    let digests = vec![checksum(FNV1A_64.clone(), fnv(&body).await)];
    let (id, state, storage) = stopped_at(Served {
        gate_at: 8 * MIB,
        ..Served::new(body.clone(), digests.clone())
    })
    .await;
    let resumed = Arc::new(Served {
        gate_at: 10 * MIB,
        ..Served::new(body, digests)
    });
    let fixture = Fixture::start(Setup {
        state,
        storage,
        hold_reads_from: 4 * MIB,
        ..Setup::new(resumed.clone())
    })
    .await;
    fixture.held().await;
    resumed.gate.send_replace(true);
    fixture.until(id, |job| job.state == State::Verifying).await;
    (fixture, id)
}

#[tokio::test(start_paused = true)]
async fn pausing_while_hashing_catches_up_lets_go_of_the_part() {
    let (fixture, id) = held_catching_up().await;
    let released = fixture.reads.released_parts();

    fixture.engine.pause(id).await.expect("pause");
    idle().await;

    assert_eq!(
        fixture.reads.released_parts(),
        released + 1,
        "the attempt still holds the part"
    );
    assert!(matches!(
        fixture.engine.job(id).await.expect("job").state,
        State::Paused { .. }
    ));
}

#[tokio::test(start_paused = true)]
async fn removing_while_hashing_catches_up_deletes_the_part() {
    let (fixture, id) = held_catching_up().await;
    let released = fixture.reads.released_parts();

    let removed = within(fixture.engine.remove(id, Data::KeepFinished)).await;

    assert!(removed.is_some(), "the removal waited for hashing");
    assert!(
        fixture.reads.released_parts() > released,
        "the attempt still holds the part"
    );
    assert!(fixture.engine.job(id).await.is_err(), "the job is still there");
}

#[tokio::test(start_paused = true)]
async fn verifying_reports_progress_from_where_hashing_during_the_transfer_got() {
    let (fixture, id) = held_catching_up().await;

    fixture.reads.release();
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    let verified = fixture.events.verified_bytes();
    assert_eq!(
        verified[verified.len().saturating_sub(2)..],
        [8 * MIB, 12 * MIB],
        "verifying went quiet while it caught up: {verified:?}"
    );
}
