//! A `Retry-After` is honored up to `retry.max_after`, and the user's
//! **Retry** starts a job at once whatever its host's quiet period
//! (FEATURES F-2.3). Time is paused, so it moves only when every task waits.

use crate::support;

use std::sync::Arc;
use std::time::Duration;

use crate::support::quiet_host::{
    GATE, SAME_HOST, add, at, busy_for, complete, failure, requests_to, settings, start_with,
};
use crate::support::served::{BUSY_FOR, EndGates, Fixture, Served, Setup, UNIT, body, storage};
use crate::support::{BLOCK, GatedProtocol, PausedClock, URL, idle, within};
use bw_app::Settings;
use bw_core::job::{JobErrorKind, State};
use bw_core::log::LogEvent;
use bw_core::ports::{AdapterFailure, Retry};
use bw_testkit::fakes::{FNV1A_32, MemoryState, MemoryStorage};
use tokio::sync::watch;

fn probes_of_second_file(breaking: &support::Breaking) -> Vec<tokio::time::Instant> {
    let requests = requests_to(breaking, SAME_HOST).into_iter();
    requests
        .filter(|request| request.is_probe)
        .map(|request| request.at)
        .collect()
}

fn refused() -> AdapterFailure {
    AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Fatal, "HTTP 403")
}

#[tokio::test(start_paused = true)]
async fn a_retry_after_past_the_limit_holds_the_host_only_for_the_limit() {
    let limited = Settings {
        retry_max_after: Duration::from_secs(60),
        ..settings()
    };
    let (fixture, breaking) = start_with(
        limited,
        GatedProtocol::gated_at(GATE),
        Arc::new(PausedClock::default()),
    )
    .await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(3600)));
    add(&fixture, URL).await;
    let replied = failure(&fixture, &breaking, 1).await;

    let added = add(&fixture, SAME_HOST).await;
    fixture.protocol.release();
    tokio::time::sleep_until(replied + Duration::from_secs(61)).await;
    complete(&fixture, &[added]).await;

    let logged = fixture.logged(added).await;
    let is_busy = |event: &LogEvent| matches!(event, LogEvent::HostBusy { .. });
    assert!(logged.iter().any(is_busy), "{logged:?}");
    let probes = probes_of_second_file(&breaking);
    assert!(
        probes
            .iter()
            .all(|probe| *probe >= replied + Duration::from_secs(60)),
        "{probes:?}"
    );
    assert!(
        probes
            .iter()
            .all(|probe| *probe < replied + Duration::from_secs(120)),
        "{probes:?}"
    );
}

/// A failed job of the second file, and a first job that quiets the host
/// for `seconds` once it is failed.
async fn failed_beside_a_quiet_host(
    seconds: u64,
) -> (support::Fixture, Arc<support::Breaking>, bw_core::ids::JobId) {
    let clock = Arc::new(PausedClock::default());
    let (fixture, breaking) = start_with(settings(), GatedProtocol::gated_at(GATE), clock).await;
    breaking.fail_next_probe_of(SAME_HOST, refused());
    let failed = add(&fixture, SAME_HOST).await;
    fixture.wait_for(failed, |job| job.state.is_terminal()).await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(seconds)));
    add(&fixture, URL).await;
    failure(&fixture, &breaking, 2).await;
    (fixture, breaking, failed)
}

#[tokio::test(start_paused = true)]
async fn retry_starts_a_job_at_once_whatever_its_hosts_quiet_period() {
    let (fixture, breaking, failed) = failed_beside_a_quiet_host(3600).await;
    let replied = breaking.failed_at()[1];
    let earlier = probes_of_second_file(&breaking).len();

    fixture.engine.retry(failed, false).await.expect("retry");
    fixture.protocol.release();
    fixture.wait_for_state(failed, State::Complete).await;

    let probes = probes_of_second_file(&breaking);
    assert!(probes.len() > earlier, "the retry probed: {probes:?}");
    assert!(
        probes
            .iter()
            .all(|probe| *probe < replied + Duration::from_secs(3600)),
        "{probes:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_new_retry_after_to_the_retried_job_quiets_the_host_again() {
    let (fixture, breaking, failed) = failed_beside_a_quiet_host(10).await;
    breaking.fail_next_probe_of(SAME_HOST, busy_for(30));

    fixture.engine.retry(failed, false).await.expect("retry");
    let replied = failure(&fixture, &breaking, 3).await;
    let other = add(&fixture, SAME_HOST).await;
    fixture.protocol.release();
    tokio::time::sleep_until(replied + Duration::from_secs(31)).await;
    complete(&fixture, &[failed, other]).await;

    let probes = probes_of_second_file(&breaking);
    let later: Vec<_> = probes.iter().filter(|probe| **probe > replied).collect();
    assert!(!later.is_empty());
    assert!(
        later
            .iter()
            .all(|probe| **probe >= replied + Duration::from_secs(30)),
        "{probes:?}"
    );
}

/// Two connections asking piece by piece, as content digests make them.
/// A piece request is answered `503` with `Retry-After: 30`; the other
/// connection finishes the piece it is in but asks for no other until the
/// 30 s are over.
#[tokio::test(start_paused = true)]
async fn a_retry_after_holds_back_the_next_piece_of_every_connection() {
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        gate_at: 6 * UNIT,
        ..Served::new(body(8 * UNIT), Vec::new())
    });
    protocol.busy_at.lock().expect("busy").push(2 * UNIT);
    let setup = Setup {
        connections: 2,
        piece: UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());
    idle().await;

    protocol.gate.send_replace(true);

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    let requested = protocol.requested.lock().expect("requests").clone();
    let busy = requested.iter().position(|(_, start)| *start == 2 * UNIT);
    let (replied, _) = requested[busy.expect("the busy request")];
    let later = &requested[busy.expect("the busy request") + 1..];
    assert!(
        later.iter().all(|(at, _)| *at >= replied + BUSY_FOR),
        "{requested:?}"
    );
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(8 * UNIT)[..]));
}

/// `Retry-After: 0` still holds back the job's next request for the
/// retry gap (NFR-R3): the other connection, past its piece, waits too.
#[tokio::test(start_paused = true)]
async fn a_retry_after_of_zero_holds_back_the_next_piece_for_the_retry_gap() {
    let gap = Duration::from_millis(250);
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        gate_at: 6 * UNIT,
        busy_for: Duration::ZERO,
        ..Served::new(body(8 * UNIT), Vec::new())
    });
    protocol.busy_at.lock().expect("busy").push(2 * UNIT);
    let setup = Setup {
        connections: 2,
        piece: UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());
    idle().await;

    protocol.gate.send_replace(true);

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    let requested = protocol.requested.lock().expect("requests").clone();
    let busy = requested.iter().position(|(_, start)| *start == 2 * UNIT);
    let (replied, _) = requested[busy.expect("the busy request")];
    let later = &requested[busy.expect("the busy request") + 1..];
    assert!(!later.is_empty());
    assert!(later.iter().all(|(at, _)| *at >= replied + gap), "{requested:?}");
}

/// What an engine left when it stopped a three-connection job of `len`
/// bytes whose responses gave content digests, before any counted.
async fn stopped_with_digests(len: u64) -> (bw_core::ids::JobId, Arc<MemoryState>, Arc<MemoryStorage>) {
    let (state, storage) = (Arc::new(MemoryState::default()), storage());
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        gate_at: UNIT,
        ..Served::new(body(len), Vec::new())
    });
    let first = Fixture::start(Setup {
        state: state.clone(),
        storage: storage.clone(),
        connections: 3,
        ..Setup::new(protocol.clone())
    })
    .await;
    let id = first.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());
    first.engine.stop().await;
    (id, state, storage)
}

/// A job whose server sent digests before asks in pieces. The first
/// range's request waits for its headers, and the second range's first
/// piece for its last byte; the third connection takes half of the second
/// range, and its request is refused `503`, `Retry-After: 30`. The second
/// connection, past its first piece, then gives the rest back, and the
/// first range's request, answered only then, is refused too. No connection runs, but the given-back range
/// still waits in line, so the attempt goes on.
#[tokio::test(start_paused = true)]
async fn a_range_given_back_in_a_quiet_period_keeps_the_attempt_going() {
    let (id, state, storage) = stopped_with_digests(12 * UNIT).await;
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        held_open_at: 0,
        open_gate: Some(watch::Sender::new(false)),
        end_gates: EndGates::at(&[6 * UNIT]),
        ..Served::new(body(12 * UNIT), Vec::new())
    });
    protocol.busy_at.lock().expect("busy").extend([0, 9 * UNIT]);
    let setup = Setup {
        state,
        storage,
        connections: 3,
        piece: UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    // The third connection's request, half of the second range, has been refused.
    idle().await;
    assert!(protocol.end_gates.end_in(&[6 * UNIT]).await);

    let open_gate = protocol.open_gate.as_ref().expect("an open gate");
    open_gate.send_replace(true);
    idle().await;

    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.state, State::Active, "the attempt ended");
    assert_eq!(fixture.settled(id).await.state, State::Complete);
    assert_eq!(protocol.probes(), 1, "the attempt ended");
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(12 * UNIT)[..]));
}
