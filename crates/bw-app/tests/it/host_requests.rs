use bw_core::locator::Locator;
use bw_core::request::RequestContext;

use crate::support::body;
use crate::support::hosted::{Hosted, capped};

const FIRST: &str = "https://example.com/first/file.bin";
const SECOND: &str = "https://example.com/second/file.bin";

#[tokio::test(start_paused = true)]
async fn a_lone_job_on_a_host_limited_to_one_connection_completes() {
    let hosted = Hosted::start(capped(1, 64)).await;
    let id = hosted.add(FIRST).await;

    hosted.serve_until_complete(&[id]).await;

    let arrived = hosted.server.arrived();
    assert!(arrived[0].is_probe, "{arrived:?}");
    assert_eq!(hosted.server.peaks(), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn a_job_opens_as_many_connections_as_its_host_allows() {
    let hosted = Hosted::start(capped(2, 64)).await;
    let id = hosted.add(FIRST).await;
    let probe = hosted.held_of(FIRST).await;
    hosted.server.serve(probe.id);

    hosted
        .held("two range requests", |_| hosted.server.held().len() == 2)
        .await;
    hosted.serve_until_complete(&[id]).await;

    assert_eq!(hosted.server.peaks(), (2, 2));
}

#[tokio::test(start_paused = true)]
async fn two_jobs_on_a_host_limited_to_one_connection_both_complete() {
    let hosted = Hosted::start(capped(1, 64)).await;
    let ids = [hosted.add(FIRST).await, hosted.add(SECOND).await];

    hosted.serve_until_complete(&ids).await;

    let probes = hosted.server.arrived().into_iter().filter(|held| held.is_probe);
    assert_eq!(probes.count(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_probe_without_a_job_answers_what_the_server_said() {
    let hosted = Hosted::start(capped(1, 64)).await;
    let input = Locator::parse(FIRST).expect("test URL");

    let probing = hosted.engine.probe(input, RequestContext::default());
    let serving = async {
        let probe = hosted.held_of(FIRST).await;
        hosted.server.serve(probe.id);
    };
    let (probe, ()) = tokio::join!(probing, serving);

    assert_eq!(probe.expect("probe").size, Some(body().len() as u64));
}
