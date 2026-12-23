//! The host's epoch ticker (ADR-0005): a call it cannot guard is not made
//! and keeps its instance, and no ticker outlives the host. The ticker is
//! the test's own (`ManualTicker`), so nothing here waits on a thread.

use crate::support::guest::{Guest, RESULT};
use crate::support::host::{Harness, request};
use crate::support::timing::poll_once;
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
async fn dropping_the_host_stops_its_ticker_and_refuses_later_calls() {
    let harness = Harness::new();
    let spinning = Guest::new().body(RESOLVE, "(loop (br 0))\n unreachable");
    let mut busy = harness.start(&spinning.build(), "", &[]).await.expect("starts");
    let mut idle = harness.start(&answering(), "", &[]).await.expect("starts");
    let request = request();
    let mut resolve = std::pin::pin!(busy.resolve(&request));
    assert!(
        poll_once(&mut resolve).await.is_pending(),
        "the call yields at its first tick"
    );
    let was_running = harness.ticks.is_running();

    drop(harness.host);
    let is_running = harness.ticks.is_running();
    let later = idle.resolve(&request).await;

    assert!(was_running, "the ticker runs while the call is in flight");
    assert!(!is_running, "the ticker stopped with the host");
    assert_eq!(later.expect_err("refused").kind, FaultKind::Unguarded);
}
