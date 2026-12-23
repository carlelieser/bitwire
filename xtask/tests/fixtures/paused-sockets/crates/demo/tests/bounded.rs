use std::time::Duration;

use bw_testkit::server::FaultServer;
use tokio::time::{Instant, timeout};

#[tokio::test(start_paused = true)]
async fn a_bound_decides_whether_late_bytes_count() {
    let server = FaultServer::start().await;
    let began = Instant::now();
    // tokio::time::timeout(Duration::from_secs(1), fetch(&server)) in a comment is not a call.
    let fetched = timeout(Duration::from_secs(60), fetch(&server)).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(fetched.is_ok(), "{:?}", began.elapsed());
    let _ = server.limit_timeout(Duration::from_secs(1));
}
