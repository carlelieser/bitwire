use std::time::Duration;

#[tokio::test(start_paused = true)]
async fn a_bound_in_paused_time_without_sockets_is_exact() {
    let ended = tokio::time::timeout(Duration::from_secs(60), work()).await;
    assert!(ended.is_ok());
}
