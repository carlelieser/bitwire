use std::sync::Arc;

use crate::support;

use crate::support::{BLOCK, Fixture, GatedProtocol, PausedClock, Setup, folder, idle, settled};
use bw_app::{AddJob, Data, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;

const FIRST: &str = "https://example.com/first/file.bin";
const SECOND: &str = "https://example.com/second/file.bin";
const ELSEWHERE: &str = "https://example.org/other/file.bin";

/// Two connections per job over single-block ranges, under the given caps.
fn capped(per_host: usize, global: usize) -> Setup {
    Setup {
        settings: Settings {
            connections_per_job: 2,
            connections_per_host: per_host,
            connections_global: global,
            min_segment: BLOCK,
            ..support::settings()
        },
        ..Setup::default()
    }
}

/// Adds `url` into a folder of its own.
async fn add(fixture: &Fixture, url: &str) -> JobId {
    let add = AddJob {
        input: Locator::parse(url).expect("fixture URL"),
        directory: Some(folder().join(url.replace(['/', ':'], "_"))),
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

/// Two jobs that want four connections between them, under a cap of three.
async fn under_a_cap_of_three(setup: Setup, urls: [&str; 2]) -> Fixture {
    let fixture = Fixture::start_with(setup, GatedProtocol::held()).await;
    let ids = [add(&fixture, urls[0]).await, add(&fixture, urls[1]).await];
    let protocol = &fixture.protocol;

    fixture
        .until("both jobs connected", || {
            let is_each_connected = urls.iter().all(|url| protocol.live(url) > 0);
            is_each_connected && protocol.peak() >= 3
        })
        .await;
    protocol.release();
    for id in ids {
        fixture.wait_for_state(id, State::Complete).await;
    }
    fixture
}

#[tokio::test(start_paused = true)]
async fn jobs_on_one_host_share_its_cap() {
    let fixture = under_a_cap_of_three(capped(3, 64), [FIRST, SECOND]).await;

    assert_eq!(fixture.protocol.peak(), 3);
}

#[tokio::test(start_paused = true)]
async fn jobs_on_different_hosts_share_the_global_cap() {
    let fixture = under_a_cap_of_three(capped(16, 3), [FIRST, ELSEWHERE]).await;

    assert_eq!(fixture.protocol.peak(), 3);
}

#[tokio::test(start_paused = true)]
async fn a_job_alone_opens_every_connection_it_may() {
    let fixture = Fixture::start_with(capped(2, 2), GatedProtocol::held()).await;
    let id = add(&fixture, FIRST).await;

    fixture
        .until("two connections", || fixture.protocol.live(FIRST) == 2)
        .await;
    fixture.protocol.release();
    fixture.wait_for_state(id, State::Complete).await;
}

/// How a job lets go of its connections.
#[derive(Clone, Copy, Debug)]
enum Ending {
    Pause,
    Removal,
    Failure,
}

#[tokio::test(start_paused = true)]
async fn a_waiting_job_takes_the_connections_another_lets_go_of() {
    for ending in [Ending::Pause, Ending::Removal, Ending::Failure] {
        let protocol = GatedProtocol::held().failing_streams_of(FIRST);
        let clock = Arc::new(PausedClock::default());
        let setup = Setup {
            settings: capped(2, 64).settings,
            ..Setup::on_clock(Arc::clone(&clock))
        };
        let fixture = Fixture::start_with(setup, protocol).await;
        let holder = add(&fixture, FIRST).await;
        fixture
            .until("the cap taken", || fixture.protocol.live(FIRST) == 2)
            .await;
        let waiter = add(&fixture, SECOND).await;
        settled(&clock).await;
        let state = fixture.engine.job(waiter).await.expect("job exists").state;
        assert_eq!(state, State::Starting, "its probe waits in line, {ending:?}");

        end(&fixture, holder, ending).await;
        fixture.protocol.release();

        fixture.wait_for_state(waiter, State::Complete).await;
        assert_eq!(fixture.protocol.peak(), 2, "{ending:?}");
    }
}

/// Ends `id`'s connections; a failure is the gate opening on streams that fail.
async fn end(fixture: &Fixture, id: JobId, ending: Ending) {
    match ending {
        Ending::Pause => {
            fixture.engine.pause(id).await.expect("pause");
        }
        Ending::Removal => {
            fixture.engine.remove(id, Data::Keep).await.expect("remove");
        }
        Ending::Failure => return,
    }
    fixture
        .until("the connections closed", || fixture.protocol.live(FIRST) == 0)
        .await;
}

fn limits(per_host: Option<u16>, global: Option<u16>) -> SettingsPatch {
    SettingsPatch {
        connections_per_host: per_host,
        connections_global: global,
        ..SettingsPatch::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_raised_host_limit_opens_connections_a_job_was_waiting_for() {
    let fixture = Fixture::start_with(capped(1, 64), GatedProtocol::held()).await;
    let id = add(&fixture, FIRST).await;
    fixture
        .until("one connection", || fixture.protocol.live(FIRST) == 1)
        .await;
    idle().await;
    assert_eq!(fixture.protocol.live(FIRST), 1);

    fixture
        .engine
        .patch_settings(&limits(Some(2), None))
        .await
        .expect("patch");

    fixture
        .until("two connections", || fixture.protocol.live(FIRST) == 2)
        .await;
    fixture.protocol.release();
    fixture.wait_for_state(id, State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn a_lowered_host_limit_keeps_open_connections_and_caps_the_next() {
    let fixture = Fixture::start_with(capped(2, 64), GatedProtocol::held()).await;
    let holder = add(&fixture, FIRST).await;
    fixture
        .until("the cap taken", || fixture.protocol.live(FIRST) == 2)
        .await;

    fixture
        .engine
        .patch_settings(&limits(Some(1), None))
        .await
        .expect("patch");
    let waiter = add(&fixture, SECOND).await;
    idle().await;
    assert_eq!(fixture.protocol.live(FIRST), 2, "open connections stay");
    assert_eq!(fixture.protocol.live(SECOND), 0);

    fixture.engine.pause(holder).await.expect("pause");
    fixture
        .until("the waiter connected", || fixture.protocol.live(SECOND) >= 1)
        .await;
    idle().await;
    assert_eq!(fixture.protocol.live(SECOND), 1);
    fixture.protocol.release();
    fixture.wait_for_state(waiter, State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn raising_a_limit_again_before_connections_close_loses_no_place() {
    let fixture = Fixture::start_with(capped(2, 64), GatedProtocol::held()).await;
    let holder = add(&fixture, FIRST).await;
    fixture
        .until("the cap taken", || fixture.protocol.live(FIRST) == 2)
        .await;
    fixture
        .engine
        .patch_settings(&limits(Some(1), None))
        .await
        .expect("patch");
    fixture
        .engine
        .patch_settings(&limits(Some(2), None))
        .await
        .expect("patch");

    let waiter = add(&fixture, SECOND).await;
    idle().await;
    assert_eq!(
        fixture.protocol.live(SECOND),
        0,
        "no place is added while all are out"
    );
    fixture.engine.pause(holder).await.expect("pause");

    fixture
        .until("the waiter has both", || fixture.protocol.live(SECOND) == 2)
        .await;
    fixture.protocol.release();
    fixture.wait_for_state(waiter, State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn a_lowered_total_limit_caps_connections_opened_afterwards() {
    let fixture = Fixture::start_with(capped(16, 4), GatedProtocol::held()).await;
    let holder = add(&fixture, FIRST).await;
    fixture
        .until("two connections", || fixture.protocol.live(FIRST) == 2)
        .await;
    fixture
        .engine
        .patch_settings(&limits(None, Some(1)))
        .await
        .expect("patch");

    let waiter = add(&fixture, ELSEWHERE).await;
    idle().await;
    assert_eq!(fixture.protocol.live(ELSEWHERE), 0, "the total is already past 1");
    fixture.engine.pause(holder).await.expect("pause");

    fixture
        .until("the waiter connected", || fixture.protocol.live(ELSEWHERE) >= 1)
        .await;
    idle().await;
    assert_eq!(fixture.protocol.live(ELSEWHERE), 1);
    fixture.protocol.release();
    fixture.wait_for_state(waiter, State::Complete).await;
}
