use std::time::Duration;

use tokio::time::Instant;

#[tokio::test(start_paused = true)]
async fn waits_on_paused_time() {
    let started = Instant::now();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(started.elapsed(), Duration::from_secs(1));
}
