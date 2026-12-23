use std::time::Duration;

#[tokio::test(flavor = "multi_thread")]
async fn settles_by_scheduling() {
    let clock = ManualClock::new();
    // clock.advance(Duration::from_secs(9)) in a comment is not a call.
    clock.advance(Duration::from_secs(1));
    tokio::task::yield_now().await;
    assert!(lookup().await.is_some());
}
