use crate::support;

use std::sync::Arc;
use std::time::Duration;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder};
use bw_app::{AddJob, AppError, Settings, Tuning};
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, DomainEvent, HostProfile, Retry, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;

const HOST: &str = "https://example.com:443";

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

/// Two connections over two-block halves that never split further, with
/// fast sampling. Racing is off unless a test turns it on.
fn halves(state: Arc<MemoryState>, tuning: Tuning) -> Setup {
    Setup {
        state,
        settings: Settings {
            connections_per_job: 2,
            min_segment: 2 * BLOCK,
            tuning,
            ..support::settings()
        },
        ..Setup::default()
    }
}

fn fast_tuning() -> Tuning {
    Tuning {
        sample_every: Duration::from_millis(20),
        slow_for: Duration::from_millis(40),
        endgame_permille: 0,
        ..Tuning::default()
    }
}

async fn finished(fixture: &Fixture) -> Vec<std::ops::Range<u64>> {
    let job = fixture.engine.add(add()).await.expect("add");
    fixture.wait_for_state(job.id, State::Complete).await;
    let file = fixture.storage.file(&folder().join("file.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
    let mut opens = fixture.protocol.opens();
    opens.sort_by_key(|range| range.start);
    opens
}

#[tokio::test(start_paused = true)]
async fn a_stalled_connection_hands_its_range_to_a_new_one() {
    let protocol = GatedProtocol::open()
        .with_chunk_delay(Duration::from_millis(5))
        .stalling_first_at(2 * BLOCK);
    let fixture = Fixture::start_with(halves(Arc::default(), fast_tuning()), protocol).await;

    let opens = finished(&fixture).await;

    assert_eq!(
        opens,
        vec![0..2 * BLOCK, 2 * BLOCK..4 * BLOCK, 2 * BLOCK..4 * BLOCK]
    );
}

#[tokio::test(start_paused = true)]
async fn in_the_endgame_a_stalled_range_is_raced() {
    let tuning = Tuning {
        endgame_permille: 1_000,
        slow_for: Duration::from_secs(60),
        ..fast_tuning()
    };
    let protocol = GatedProtocol::open().stalling_first_at(2 * BLOCK);
    let fixture = Fixture::start_with(halves(Arc::default(), tuning), protocol).await;

    let opens = finished(&fixture).await;

    assert_eq!(
        opens,
        vec![0..2 * BLOCK, 2 * BLOCK..4 * BLOCK, 2 * BLOCK..4 * BLOCK]
    );
}

#[tokio::test(start_paused = true)]
async fn a_racer_writes_its_bytes_where_its_request_started() {
    let tuning = Tuning {
        endgame_permille: 1_000,
        slow_for: Duration::from_secs(60),
        ..fast_tuning()
    };
    // The racer's request is answered only after the slow original has
    // written further into the range the racer asked for.
    let protocol = GatedProtocol::open()
        .slowing_first_at(2 * BLOCK, Duration::from_millis(10))
        .answering_late_after(2, Duration::from_millis(100));
    let fixture = Fixture::start_with(halves(Arc::default(), tuning), protocol).await;

    let opens = finished(&fixture).await;

    assert_eq!(opens.len(), 3, "one race: {opens:?}");
}

#[tokio::test(start_paused = true)]
async fn a_server_pushing_back_lowers_the_count_without_failing_the_job() {
    let state = Arc::new(MemoryState::default());
    let protocol = GatedProtocol::open().with_chunk_delay(Duration::from_millis(5));
    let busy = AdapterFailure::new(
        JobErrorKind::HttpStatus,
        Retry::TransientAfter(Duration::from_secs(1)),
        "HTTP 429",
    );
    protocol.fail_next_open(busy);
    let fixture = Fixture::start_with(halves(Arc::clone(&state), fast_tuning()), protocol).await;

    finished(&fixture).await;

    let waited = fixture.events.events().into_iter().any(|event| {
        matches!(
            event,
            DomainEvent::JobState {
                current: State::Waiting,
                ..
            }
        )
    });
    assert!(!waited, "the attempt went on with one connection");
    let profile = state.host_profile(HOST).await.expect("read").expect("a profile");
    assert_eq!(profile.connections, 1, "the host learned to take one connection");
}

#[tokio::test(start_paused = true)]
async fn a_learned_count_is_where_the_next_download_starts() {
    let state = Arc::new(MemoryState::default());
    let profile = HostProfile {
        connections: 1,
        updated_at: Timestamp(i64::MAX / 2),
    };
    let write = StateWrite::PutHostProfile {
        host: HOST.to_owned(),
        profile,
    };
    state.commit(vec![write]).await.expect("seed");
    let setup = halves(state, Tuning::default());

    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    assert_eq!(
        finished(&fixture).await,
        vec![0..4 * BLOCK],
        "one connection, as learned"
    );
}

/// The job's connections once one has received bytes.
async fn downloading(fixture: &Fixture) -> bw_app::OpenConnections {
    let job = fixture.engine.add(add()).await.expect("add");
    let look = async || {
        let open = fixture.engine.connections(job.id).await.expect("connections");
        if open.target.is_some() {
            Ok(open)
        } else {
            Err(format!("{open:?}"))
        }
    };
    fixture.watch().until("the job downloading", look).await
}

#[tokio::test(start_paused = true)]
async fn a_running_job_reports_its_target_and_what_the_host_allows() {
    let state = Arc::new(MemoryState::default());
    let profile = HostProfile {
        connections: 1,
        updated_at: Timestamp(i64::MAX / 2),
    };
    let write = StateWrite::PutHostProfile {
        host: HOST.to_owned(),
        profile,
    };
    state.commit(vec![write]).await.expect("seed");
    let setup = halves(state, Tuning::default());
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await;

    let open = downloading(&fixture).await;

    assert_eq!((open.target, open.host_limit), (Some(1), Some(1)));
    fixture.protocol.release();
}

#[tokio::test(start_paused = true)]
async fn a_host_without_a_learned_count_reports_no_limit() {
    let setup = halves(Arc::default(), Tuning::default());
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await;

    let open = downloading(&fixture).await;

    assert_eq!((open.target, open.host_limit), (Some(2), None));
    fixture.protocol.release();
}

/// A checked piece is a whole number of segment-map blocks; any other
/// value would make requests that disagree on where a piece ends.
#[tokio::test(start_paused = true)]
async fn a_checked_piece_of_part_of_a_block_stops_the_engine_from_starting() {
    for checked_piece in [0, BLOCK + 1] {
        let tuning = Tuning {
            checked_piece,
            ..Tuning::default()
        };
        let started = Fixture::try_start_with(halves(Arc::default(), tuning), GatedProtocol::open()).await;

        assert!(
            matches!(started, Err(AppError::InvalidInput(_))),
            "{checked_piece} was accepted"
        );
    }
}
