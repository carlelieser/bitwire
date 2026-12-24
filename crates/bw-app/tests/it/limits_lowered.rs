//! FEATURES F-2.1: a limit lowered at run time holds back every request
//! not yet sent, one that already took its place under the host's limit
//! and waits for the global one included; requests already open go on.

use bw_app::AppError;
use bw_core::api::settings::SettingsPatch;
use bw_core::locator::Locator;
use bw_core::ports::Probe;
use bw_core::request::RequestContext;
use tokio::task::JoinHandle;

use crate::support::hosted::{Hosted, capped};

const OPEN: &str = "https://example.org/open/file.bin";
const ELSEWHERE: &str = "https://example.net/elsewhere/file.bin";
const WAITING: &str = "https://example.org/waiting/file.bin";

/// Two connections per host, two in all: a `job.probe` holds one on the
/// host, another holds the other global one, and a job's probe takes the
/// host's second place to wait for a global one. The host's limit then
/// falls to one; as the global place comes free, the job's probe still
/// waits, for the host's place the open probe holds.
#[tokio::test(start_paused = true)]
async fn a_lowered_host_limit_holds_back_a_request_waiting_for_the_global_one() {
    let hosted = Hosted::start(capped(2, 2)).await;
    let open = spawn_probe(&hosted, OPEN);
    let open_request = hosted.held_of(OPEN).await;
    let elsewhere = spawn_probe(&hosted, ELSEWHERE);
    let elsewhere_request = hosted.held_of(ELSEWHERE).await;
    hosted.add(WAITING).await;
    hosted.settled().await;

    let lowered = SettingsPatch {
        connections_per_host: Some(1),
        ..SettingsPatch::default()
    };
    hosted.engine.patch_settings(&lowered).await.expect("patch");
    hosted.server.set_limits(1, 2);
    hosted.server.serve(elsewhere_request.id);
    elsewhere
        .await
        .expect("the probe ends")
        .expect("the probe answers");
    hosted.settled().await;
    let is_sent = hosted.server.arrived().iter().any(|held| held.url == WAITING);
    assert!(!is_sent, "the job's probe went past the lowered limit");

    hosted.server.serve(open_request.id);
    open.await.expect("the probe ends").expect("the probe answers");
    hosted.held_of(WAITING).await;
    assert_eq!(hosted.server.breaches(), Vec::<String>::new());
}

/// Calls `job.probe` on `url` on a task of its own.
fn spawn_probe(hosted: &Hosted, url: &str) -> JoinHandle<Result<Probe, AppError>> {
    let engine = hosted.engine.clone();
    let input = Locator::parse(url).expect("test URL");
    tokio::spawn(async move { engine.probe(input, RequestContext::default()).await })
}
