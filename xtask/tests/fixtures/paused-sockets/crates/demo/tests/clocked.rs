use bw_testkit::fakes::ManualClock;
use bw_testkit::server::FaultServer;

#[tokio::test(start_paused = true)]
async fn the_manual_clock_moves_once_the_server_sleeps() {
    let clock = ManualClock::new();
    let server = FaultServer::start_on(clock.clone()).await;
    clock.sleeping(|_| true).await;
    clock.advance(std::time::Duration::from_secs(1));
    fetch(&server).await;
}
