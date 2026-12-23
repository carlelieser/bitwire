//! The host's epoch ticker (ADR-0005): a call it cannot guard is not made
//! and keeps its instance, and once the host drops it ticks only until the
//! last call in flight ends. The ticker is
//! the test's own (`ManualTicker`), so nothing here waits on a thread.

use std::task::Poll;

use crate::support::guest::{Guest, RESULT};
use crate::support::host::{Harness, expire, request};
use crate::support::timing::{TIMEOUT, backstop, poll_once};
use bw_plugin_host::host::FaultKind;

const RESOLVE: &str = "resolver@1.0.0-rc.1|resolve";

fn answering() -> Vec<u8> {
    Guest::new().body(RESOLVE, &format!("i32.const {RESULT}")).build()
}

#[tokio::test]
async fn a_call_the_ticker_cannot_guard_is_not_made_and_keeps_its_instance() {
    let harness = Harness::new();
    let mut instance = harness.start(&answering(), "", &[]).await.expect("starts");

    harness.ticks.refuse(true);
    let refused = instance.resolve(&request()).await;
    harness.ticks.refuse(false);
    let answered = instance.resolve(&request()).await;

    assert_eq!(refused.expect_err("refused").kind, FaultKind::Unguarded);
    assert!(answered.expect("no fault").is_ok(), "the instance still answers");
}

#[tokio::test]
async fn after_the_host_drops_a_call_in_flight_keeps_its_ticks_and_later_calls_are_refused() {
    // With no fuel yields, a call that missed a tick would spin to its
    // fuel backstop and end; the manual ticker refuses to tick once the
    // host no longer holds it started.
    let harness = Harness::with_config(backstop(4_000_000));
    let spinning = Guest::new().body(RESOLVE, "(loop (br 0))\n unreachable");
    let mut busy = harness.start(&spinning.build(), "", &[]).await.expect("starts");
    let mut idle = harness.start(&answering(), "", &[]).await.expect("starts");
    let request = request();
    let mut resolve = std::pin::pin!(busy.resolve(&request));
    assert!(
        poll_once(&mut resolve).await.is_pending(),
        "the call yields at its first tick"
    );

    drop(harness.host);
    let later = idle.resolve(&request).await;
    for tick in 0..3 {
        harness.ticks.tick();
        assert!(
            poll_once(&mut resolve).await.is_pending(),
            "the call yields at tick {tick}"
        );
    }
    let was_running = harness.ticks.is_running();
    expire(&harness.clock, TIMEOUT);
    let ended = poll_once(&mut resolve).await;

    assert_eq!(later.expect_err("refused").kind, FaultKind::Unguarded);
    assert!(was_running, "the ticker runs until the call in flight ends");
    let Poll::Ready(ended) = ended else {
        panic!("the call runs on past its timeout");
    };
    assert_eq!(ended.expect_err("timed out").kind, FaultKind::Timeout);
    assert!(
        !harness.ticks.is_running(),
        "the ticker stopped once the call settled"
    );
}
