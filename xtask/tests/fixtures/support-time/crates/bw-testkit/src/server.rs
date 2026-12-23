use std::time::Duration;

use bw_core::ports::ClockPort;

pub async fn waits_on_the_clock(clock: &dyn ClockPort) {
    clock.sleep(Duration::from_secs(1)).await;
}

pub async fn grace() {
    tokio::time::sleep(Duration::from_millis(50)).await;
}

pub async fn bounded<T>(future: impl std::future::Future<Output = T>) {
    let _ = tokio::time::timeout(Duration::from_secs(1), future).await;
}

// tokio::time::sleep in a comment is not a call.
pub fn started() -> std::time::Instant {
    std::time::Instant::now()
}
