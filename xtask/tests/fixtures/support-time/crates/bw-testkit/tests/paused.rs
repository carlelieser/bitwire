#[tokio::test(start_paused = true)]
async fn waits_on_paused_time() {
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
}
