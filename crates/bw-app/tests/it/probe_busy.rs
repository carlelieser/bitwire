//! FEATURES F-2.1: `job.probe` honours its host's quiet period, as a
//! job's requests do: while the host is quiet it answers that the host is
//! busy at once, and sends nothing.

use std::time::Duration;

use bw_app::AppError;
use bw_core::api::HostBusy;
use bw_core::locator::Locator;
use bw_core::request::RequestContext;
use tokio::time::Instant;

use crate::support::hosted::{Hosted, capped};
use crate::support::{idle, within};

const FIRST: &str = "https://example.com/first/file.bin";
const SECOND: &str = "https://example.com/second/file.bin";

#[tokio::test(start_paused = true)]
async fn a_probe_of_a_quiet_host_answers_busy_at_once_and_sends_nothing() {
    let hosted = Hosted::start(capped(4, 64)).await;
    hosted.add(FIRST).await;
    let probe = hosted.held_of(FIRST).await;
    hosted.server.busy(probe.id, Duration::from_secs(30));
    idle().await;

    let asked = Instant::now();
    let input = Locator::parse(SECOND).expect("test URL");
    let probing = hosted.engine.probe(input, RequestContext::default());
    let probed = within(probing).await.expect("the probe was answered");

    assert!(
        matches!(probed, Err(AppError::HostBusy(HostBusy::Quiet))),
        "{probed:?}"
    );
    assert_eq!(asked.elapsed(), Duration::ZERO);
    assert_eq!(hosted.server.arrived().len(), 1, "the probe was sent");
}
