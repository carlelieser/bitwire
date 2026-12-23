use bw_app::Settings;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::request::RequestContext;

use crate::support::held_host::Held;
use crate::support::hosted::{Hosted, capped};
use crate::support::{body, idle};

const FIRST: &str = "https://example.com/first/file.bin";
const SECOND: &str = "https://example.com/second/file.bin";
const ELSEWHERE: &str = "https://example.org/other/file.bin";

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

/// Starts a job on `url` and waits for its first range request, served
/// its probe.
async fn downloading(hosted: &Hosted, url: &str) -> (JobId, Held) {
    let id = hosted.add(url).await;
    let probe = hosted.held_of(url).await;
    hosted.server.serve(probe.id);
    let range = hosted.held("a range request", |held| !held.is_probe).await;
    (id, range)
}

/// Adds a job on `url` and lets it get as far as it can.
async fn waiting(hosted: &Hosted, url: &str) -> JobId {
    let id = hosted.add(url).await;
    hosted.wait_for_state(id, |state| *state == State::Starting).await;
    idle().await;
    id
}

#[tokio::test(start_paused = true)]
async fn a_probe_holds_its_hosts_connection_until_it_returns() {
    let hosted = Hosted::start(capped(1, 64)).await;
    let first = hosted.add(FIRST).await;
    let probe = hosted.held_of(FIRST).await;
    let second = waiting(&hosted, SECOND).await;
    assert_eq!(hosted.server.held(), std::slice::from_ref(&probe));

    hosted.server.serve(probe.id);

    let next = hosted.held("the next request", |_| true).await;
    assert_eq!(
        (next.url.as_str(), next.is_probe),
        (SECOND, true),
        "first in line"
    );
    hosted.serve_until_complete(&[first, second]).await;
    assert_eq!(hosted.server.peaks(), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn a_probe_waits_for_the_connection_a_download_holds() {
    let hosted = Hosted::start(capped(1, 64)).await;
    let (first, range) = downloading(&hosted, FIRST).await;

    let second = waiting(&hosted, SECOND).await;

    assert_eq!(hosted.server.held(), [range]);
    hosted.serve_until_complete(&[first, second]).await;
    assert_eq!(hosted.server.peaks(), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn a_probe_waits_for_the_global_connection_a_download_elsewhere_holds() {
    let hosted = Hosted::start(capped(16, 1)).await;
    let (first, range) = downloading(&hosted, FIRST).await;

    let second = waiting(&hosted, ELSEWHERE).await;

    assert_eq!(hosted.server.held(), [range]);
    hosted.serve_until_complete(&[first, second]).await;
    assert_eq!(hosted.server.peaks(), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn a_probe_waits_for_the_connection_a_sidecar_lookup_holds() {
    let hosted = Hosted::start(Settings {
        sidecar_discovery: true,
        ..capped(1, 64)
    })
    .await;
    let input = Locator::parse(FIRST).expect("test URL");

    let looking = hosted.engine.published_checksum(&input);
    let adding = async {
        let sidecar = hosted.held("a sidecar request", |_| true).await;
        let second = waiting(&hosted, SECOND).await;
        assert_eq!(hosted.server.held(), [sidecar]);
        second
    };
    let (published, second) = tokio::join!(looking, adding);

    assert_eq!(published, None, "the lookup ran out of time");
    hosted.serve_until_complete(&[second]).await;
    assert_eq!(hosted.server.peaks(), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn a_retried_probe_waits_in_line_again() {
    let hosted = Hosted::start(capped(1, 64)).await;
    let first = hosted.add(FIRST).await;
    let failed = hosted.held_of(FIRST).await;
    let second = waiting(&hosted, SECOND).await;

    hosted.server.fail(failed.id);
    let probe = hosted.held_of(SECOND).await;
    hosted
        .wait_for_state(first, |state| *state == State::Waiting)
        .await;
    hosted
        .wait_for_state(first, |state| *state == State::Starting)
        .await;
    idle().await;

    assert_eq!(hosted.server.held(), [probe]);
    hosted.serve_until_complete(&[first, second]).await;
    let probes = hosted
        .server
        .arrived()
        .into_iter()
        .filter(|held| held.url == FIRST && held.is_probe);
    assert_eq!(probes.count(), 2);
    assert_eq!(hosted.server.peaks(), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn a_pause_ends_a_probes_wait_for_a_connection() {
    let hosted = Hosted::start(capped(1, 64)).await;
    let (first, range) = downloading(&hosted, FIRST).await;
    let second = waiting(&hosted, SECOND).await;

    hosted.engine.pause(second).await.expect("pause");

    hosted
        .wait_for_state(second, |state| matches!(state, State::Paused { .. }))
        .await;
    assert_eq!(hosted.server.held(), [range], "the download still holds the host");
    hosted.serve_until_complete(&[first]).await;
    let arrived = hosted.server.arrived();
    assert!(arrived.iter().all(|held| held.url == FIRST), "{arrived:?}");
}

#[tokio::test(start_paused = true)]
async fn a_probe_without_a_job_waits_for_the_hosts_connection() {
    let hosted = Hosted::start(capped(1, 64)).await;
    let (first, range) = downloading(&hosted, FIRST).await;
    let input = Locator::parse(SECOND).expect("test URL");

    let probing = hosted.engine.probe(input, RequestContext::default());
    let serving = async {
        idle().await;
        assert_eq!(hosted.server.held(), [range]);
        loop {
            let held = hosted.held("a request", |_| true).await;
            hosted.server.serve(held.id);
            if held.url == SECOND {
                return;
            }
        }
    };
    let (probe, ()) = tokio::join!(probing, serving);

    assert!(probe.is_ok(), "{probe:?}");
    hosted.serve_until_complete(&[first]).await;
    assert_eq!(hosted.server.peaks(), (1, 1));
}
