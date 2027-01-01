use crate::support;

use std::time::Duration;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, AppError, Segments, Settings, Tuning};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::DomainEvent;

async fn start(protocol: GatedProtocol) -> Fixture {
    let tuning = Tuning {
        sample_every: Duration::from_millis(20),
        slow_for: Duration::from_secs(60),
        endgame_permille: 0,
        ..Tuning::default()
    };
    let setup = Setup {
        settings: Settings {
            connections_per_job: 2,
            min_segment: 2 * BLOCK,
            tuning,
            ..support::settings()
        },
        ..Setup::default()
    };
    Fixture::start_with(setup, protocol).await
}

async fn add(fixture: &Fixture) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

async fn held(fixture: &Fixture, id: JobId) -> Segments {
    settled(fixture, id, &[0..BLOCK, 2 * BLOCK..4 * BLOCK]).await
}

async fn settled(fixture: &Fixture, id: JobId, expected: &[std::ops::Range<u64>]) -> Segments {
    let look = async || {
        let segments = fixture.engine.segments(id).await.expect("segments");
        let open = fixture.engine.connections(id).await.expect("connections");
        let is_settled = segments.complete == expected && open.connections.len() == 1;
        if is_settled {
            Ok(segments)
        } else {
            Err(format!("{segments:?} {open:?}"))
        }
    };
    fixture.watch().until("the job held", look).await
}

#[tokio::test(start_paused = true)]
async fn a_running_job_shows_what_it_wrote_and_what_its_connections_fetch() {
    let fixture = start(GatedProtocol::gated_at(BLOCK)).await;
    let id = add(&fixture).await;

    let segments = held(&fixture, id).await;

    assert_eq!(segments.size, Some(4 * BLOCK));
    let open = fixture.engine.connections(id).await.expect("connections");
    assert_eq!(open.connections[0].remaining, BLOCK..2 * BLOCK);
    assert!(!open.connections[0].is_racer);
    assert_eq!(open.host.as_deref(), Some("example.com"));
}

#[tokio::test(start_paused = true)]
async fn a_paused_job_shows_its_stored_blocks_and_no_connections() {
    let fixture = start(GatedProtocol::gated_at(BLOCK)).await;
    let id = add(&fixture).await;
    held(&fixture, id).await;

    fixture.engine.pause(id).await.expect("pause");
    fixture
        .wait_for(id, |job| matches!(job.status.state, State::Paused { .. }))
        .await;

    let look = async || {
        let open = fixture.engine.connections(id).await.expect("connections");
        if open.connections.is_empty() {
            Ok(())
        } else {
            Err(format!("{open:?}"))
        }
    };
    fixture.watch().until("the connections closed", look).await;
    let segments = fixture.engine.segments(id).await.expect("segments");
    assert_eq!(segments.complete, vec![0..BLOCK, 2 * BLOCK..4 * BLOCK]);
}

#[tokio::test(start_paused = true)]
async fn a_finished_job_is_whole_and_an_unknown_one_is_refused() {
    let fixture = start(GatedProtocol::open()).await;
    let id = add(&fixture).await;
    fixture.wait_for_state(id, State::Complete).await;

    let segments = fixture.engine.segments(id).await.expect("segments");
    assert_eq!(segments.complete, vec![0..4 * BLOCK]);
    let unknown = JobId::from_parts(1, 1);
    let refused = fixture.engine.segments(unknown).await;
    assert!(matches!(refused, Err(AppError::UnknownJob(_))), "{refused:?}");
}

#[tokio::test(start_paused = true)]
async fn a_job_missing_its_first_bytes_shows_only_what_follows() {
    let fixture = start(GatedProtocol::gated_at(0)).await;
    let id = add(&fixture).await;

    let second_half = 2 * BLOCK..4 * BLOCK;
    let segments = settled(&fixture, id, std::slice::from_ref(&second_half)).await;

    assert_eq!(segments.size, Some(4 * BLOCK));
}

#[tokio::test(start_paused = true)]
async fn bytes_inside_an_unfinished_block_count_towards_the_speed() {
    let setup = Setup {
        settings: Settings {
            connections_per_job: 1,
            ..support::settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK / 2)).await;
    add(&fixture).await;

    let is_moving = || fixture.events.events().iter().any(is_moving_without_a_block);
    fixture.until("a speed above zero", is_moving).await;
}

fn is_moving_without_a_block(event: &DomainEvent) -> bool {
    matches!(event, DomainEvent::JobProgress { completed_bytes: 0, bytes_per_second, .. } if *bytes_per_second > 0)
}

#[tokio::test(start_paused = true)]
async fn progress_counts_the_open_connections() {
    let setup = Setup {
        settings: Settings {
            connections_per_job: 1,
            ..support::settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK / 2)).await;
    add(&fixture).await;

    let has_counted = || fixture.events.events().iter().any(has_one_connection);
    fixture.until("progress counting a connection", has_counted).await;
}

fn has_one_connection(event: &DomainEvent) -> bool {
    matches!(event, DomainEvent::JobProgress { connections: 1, .. })
}

#[tokio::test(start_paused = true)]
async fn latest_readings_track_progress_until_the_job_leaves_active() {
    let setup = Setup {
        settings: Settings {
            connections_per_job: 1,
            ..support::settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK / 2)).await;
    let id = add(&fixture).await;

    let has_speed = || {
        fixture.events.events().iter().any(|event| {
            matches!(event, DomainEvent::JobProgress { bytes_per_second, .. } if *bytes_per_second > 0)
        })
    };
    fixture.until("a speed above zero", has_speed).await;

    let reading = fixture
        .engine
        .view_ports()
        .readings
        .reading(id)
        .expect("a reading was recorded");
    assert!(reading.bytes_per_second > 0);

    fixture.engine.pause(id).await.expect("pause");
    assert_eq!(fixture.engine.view_ports().readings.reading(id), None);
}
