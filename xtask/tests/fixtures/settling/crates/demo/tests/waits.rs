use std::time::Duration;

async fn until<F: Future<Output = bool>>(condition: impl Fn() -> F) {
    while !condition().await {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn settles_by_event() {
    let clock = ManualClock::new();
    clock.advance(Duration::from_secs(1));
    until(|| async { lookup().await.is_some() }).await;
}
