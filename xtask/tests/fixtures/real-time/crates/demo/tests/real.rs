use std::time::{Duration, Instant};

#[tokio::test]
async fn waits_on_real_time() {
    std::thread::sleep(Duration::from_millis(1));
    let started = Instant::now();
    // Instant::now() in a comment is not a call.
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert!(started.elapsed() > Duration::ZERO);
}
