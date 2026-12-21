//! A connection that receives nothing for `connections.stall_after` shows
//! as Stalled, whether or not bytes came before. Time is
//! a manual clock: each check reads the speed sample taken at an exact
//! moment the test moves to.

mod support;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, ConnectionStatus};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL};

const SECOND: Duration = Duration::from_secs(1);

struct Stalling {
    fixture: Fixture,
    clock: Arc<ManualClock>,
}

impl Stalling {
    async fn start(protocol: GatedProtocol) -> Self {
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let setup = Setup {
            clock: clock.clone(),
            ..Setup::default()
        };
        let fixture = Fixture::start_with(setup, protocol).await;
        Self { fixture, clock }
    }

    async fn add(&self) -> JobId {
        let add = AddJob {
            input: Locator::parse(URL).expect("URL"),
            directory: None,
            queue: None,
        };
        self.fixture.engine.add(add).await.expect("add").id
    }

    async fn written(&self, id: JobId) -> u64 {
        let segments = self.fixture.engine.segments(id).await.expect("segments");
        segments
            .complete
            .iter()
            .map(|range| range.end - range.start)
            .sum()
    }

    /// The statuses of the speed sample taken at `at`.
    async fn sampled_at(&self, id: JobId, at: Duration) -> Vec<ConnectionStatus> {
        self.clock.advance_to(at);
        self.clock
            .sleeping(|sleeper| sleeper.started == at && sleeper.due == at + SECOND)
            .await;
        let open = self.fixture.engine.connections(id).await.expect("connections");
        open.connections
            .iter()
            .map(|connection| connection.status)
            .collect()
    }
}

/// Lets the engine run until `condition` holds; the clock stands still.
async fn until<F: Future<Output = bool>>(condition: impl Fn() -> F) {
    while !condition().await {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn a_connection_silent_for_the_stall_interval_is_stalled() {
    let stalling = Stalling::start(GatedProtocol::gated_at(BLOCK)).await;
    let id = stalling.add().await;
    until(|| async { stalling.written(id).await == BLOCK }).await;

    let before = stalling.sampled_at(id, 9 * SECOND).await;
    let at_ten = stalling.sampled_at(id, 10 * SECOND).await;

    assert_eq!(before, [ConnectionStatus::Downloading]);
    assert_eq!(at_ten, [ConnectionStatus::Stalled]);
}

#[tokio::test]
async fn a_request_with_no_answer_is_stalled_counted_from_the_request() {
    let stalling = Stalling::start(GatedProtocol::held()).await;
    let id = stalling.add().await;
    stalling.fixture.protocol.requested(2).await;

    let before = stalling.sampled_at(id, 9 * SECOND).await;
    let at_ten = stalling.sampled_at(id, 10 * SECOND).await;

    assert_eq!(before, [ConnectionStatus::Connecting]);
    assert_eq!(at_ten, [ConnectionStatus::Stalled]);
}

#[tokio::test]
async fn the_stall_interval_comes_from_settings() {
    let stalling = Stalling::start(GatedProtocol::gated_at(BLOCK)).await;
    let patch = SettingsPatch {
        stall_after: Some("5s".to_owned()),
        ..SettingsPatch::default()
    };
    stalling
        .fixture
        .engine
        .patch_settings(&patch)
        .await
        .expect("patch");
    let id = stalling.add().await;
    until(|| async { stalling.written(id).await == BLOCK }).await;

    let before = stalling.sampled_at(id, 4 * SECOND).await;
    let at_five = stalling.sampled_at(id, 5 * SECOND).await;

    assert_eq!(before, [ConnectionStatus::Downloading]);
    assert_eq!(at_five, [ConnectionStatus::Stalled]);
}
