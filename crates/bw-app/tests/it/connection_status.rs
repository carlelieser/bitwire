use crate::support;

use std::time::Duration;

use crate::support::{BLOCK, Break, Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, ConnectionStatus, Settings, Tuning};
use bw_core::ids::JobId;
use bw_core::locator::Locator;

const CHUNK: u64 = 4 * 1024;

fn sampled_often(connections: usize) -> Setup {
    let tuning = Tuning {
        sample_every: Duration::from_millis(20),
        slow_for: Duration::MAX,
        endgame_permille: 0,
        ..Tuning::default()
    };
    let settings = Settings {
        connections_per_job: connections,
        min_segment: BLOCK,
        tuning,
        ..support::settings()
    };
    Setup {
        settings,
        ..Setup::default()
    }
}

async fn add(fixture: &Fixture) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

async fn statuses(fixture: &Fixture, id: JobId) -> Vec<ConnectionStatus> {
    let open = fixture.engine.connections(id).await.expect("connections");
    open.connections
        .iter()
        .map(|connection| connection.status)
        .collect()
}

/// Waits until some connection of the job has `status`.
async fn until_status(fixture: &Fixture, id: JobId, status: ConnectionStatus) {
    let look = async || {
        let seen = statuses(fixture, id).await;
        if seen.contains(&status) {
            Ok(())
        } else {
            Err(format!("{seen:?}"))
        }
    };
    fixture.watch().until("the connection status", look).await;
}

#[tokio::test(start_paused = true)]
async fn a_connection_is_connecting_until_its_first_byte() {
    let fixture = Fixture::start_with(sampled_often(1), GatedProtocol::held()).await;
    let id = add(&fixture).await;

    until_status(&fixture, id, ConnectionStatus::Connecting).await;

    assert_eq!(statuses(&fixture, id).await, [ConnectionStatus::Connecting]);
    fixture.protocol.release();
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_received_bytes_is_downloading() {
    let fixture = Fixture::start_with(sampled_often(1), GatedProtocol::gated_at(BLOCK)).await;
    let id = add(&fixture).await;

    until_status(&fixture, id, ConnectionStatus::Downloading).await;

    assert_eq!(statuses(&fixture, id).await, [ConnectionStatus::Downloading]);
}

#[tokio::test(start_paused = true)]
async fn a_connection_waiting_out_a_backoff_is_retrying_at_speed_zero() {
    let hour = bw_core::ports::Retry::TransientAfter(Duration::from_secs(3600));
    let failure =
        bw_core::ports::AdapterFailure::new(bw_core::job::JobErrorKind::HttpStatus, hour, "HTTP 503");
    let rule = Break {
        offset: BLOCK,
        times: 1,
        failure,
    };
    let protocol = GatedProtocol::gated_at(4 * BLOCK - CHUNK);
    let (fixture, _) = Fixture::start_breaking(sampled_often(2), protocol, rule).await;
    let id = add(&fixture).await;

    until_status(&fixture, id, ConnectionStatus::Retrying).await;

    let open = fixture.engine.connections(id).await.expect("connections");
    let waiting = open
        .connections
        .iter()
        .find(|connection| connection.status == ConnectionStatus::Retrying)
        .expect("a retrying connection");
    assert_eq!(waiting.bytes_per_second, 0);
}
