//! What the fault server reports as it sends a rate-capped body, so a test
//! can tell when every response waits on the clock and how many body bytes
//! went out.

use std::sync::Arc;
use std::time::Duration;

use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use bw_testkit::server::{FaultServer, Resource};

use crate::support::{alongside, get};

#[tokio::test(start_paused = true)]
async fn a_capped_body_counts_its_bytes_and_its_waits_on_the_clock() {
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let server = FaultServer::start_on(clock.clone()).await;
    let body = vec![7; 2 * 1024];
    server.serve("/file", Resource::new(body.clone()));
    server.limit_rate(Some(1024));
    let changes = server.changes();
    let sleepers = clock.watch_sleepers();

    let release = async {
        let second = Duration::from_secs(1);
        clock.sleeping(|sleeper| sleeper.due == second).await;
        let waiting = server.connections();
        assert_eq!(
            (waiting.in_flight, waiting.pacing, waiting.body_bytes),
            (1, 1, 1024)
        );
        assert!(
            sleepers.has_changed().expect("the clock lives"),
            "the sleep was seen"
        );
        clock.advance_to(second);
    };
    let reply = alongside(get(&server, "/file", &[]), release).await;

    assert_eq!(reply.body, body);
    assert_eq!(server.connections().body_bytes, 2 * 1024);
    assert!(
        changes.has_changed().expect("the server lives"),
        "the counts changed"
    );
}
