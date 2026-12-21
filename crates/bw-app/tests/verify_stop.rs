//! Stopping a job while it verifies (ARCHITECTURE §7.6): pause and remove
//! are heard however far hashing is behind, and verifying reports how far
//! it got from where it starts.

mod support;

use std::sync::Arc;

use bw_app::Data;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_testkit::fakes::FNV1A_64;
use bw_testkit::fakes::{MemoryState, MemoryStorage};
use support::served::{Fixture, MIB, Served, Setup, body, checksum, fnv, stopped_at, storage};
use support::{idle, within};

/// A 12 MiB job that a first engine stopped at 8 MiB, resumed by a second
/// engine whose reads of the part from 4 MiB on wait for the test. The
/// hashing that catches up during the transfer is held at its second chunk
/// before the transfer ends, so it is still behind once the job verifies.
async fn held_catching_up() -> (Fixture, JobId) {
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

/// A 1 MiB download whose verification is held before its first read,
/// from a server that answers one probe and then reports the link expired.
async fn held_verifying(
    state: Arc<MemoryState>,
    storage: Arc<MemoryStorage>,
) -> (Fixture, JobId, Arc<Served>) {
    let body = body(MIB);
    let protocol = Arc::new(Served {
        expires_after: 1,
        ..Served::new(body.clone(), vec![checksum(FNV1A_64.clone(), fnv(&body).await)])
    });
    let fixture = Fixture::start(Setup {
        state,
        storage,
        hold_reads_from: 0,
        ..Setup::new(protocol.clone())
    })
    .await;
    let id = fixture.add().await;
    fixture.until(id, |job| job.state == State::Verifying).await;
    fixture.held().await;
    (fixture, id, protocol)
}

#[tokio::test(start_paused = true)]
async fn a_job_paused_while_verifying_resumes_by_verifying_without_probing_again() {
    let (fixture, id, protocol) = held_verifying(Arc::default(), storage()).await;
    fixture.engine.pause(id).await.expect("pause");
    idle().await;

    fixture.reads.release();
    fixture.engine.resume(id).await.expect("resume");
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(protocol.probes(), 1, "the resumed job probed the server again");
    assert_eq!(protocol.downloads(), 1);
    assert_eq!(fixture.storage.file(&fixture.target()), Some(body(MIB).to_vec()));
}

#[tokio::test(start_paused = true)]
async fn a_job_the_engine_stopped_while_verifying_is_verified_by_the_next_engine_without_probing() {
    let (state, storage) = (Arc::new(MemoryState::default()), storage());
    let (first, id, _) = held_verifying(state.clone(), storage.clone()).await;
    let stopped = within(first.engine.stop()).await;
    assert!(stopped.is_some(), "the engine waited for hashing to stop");

    let expired = Arc::new(Served {
        expires_after: 0,
        ..Served::new(body(MIB), Vec::new())
    });
    let second = Fixture::start(Setup {
        state,
        storage,
        ..Setup::new(expired.clone())
    })
    .await;
    let done = second.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(expired.probes(), 0, "the next engine probed the server again");
    assert!(done.checksums[0].is_verified());
}
