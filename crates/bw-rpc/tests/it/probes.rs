//! `job.probe` over the wire while its host is busy (ARCHITECTURE §9.2):
//! answered apart, so later calls on the connection go first; waiting at
//! most 5 seconds on the engine's clock, then answering `connections_in_use`
//! with the limit still full; answering `host_busy` until the host's quiet
//! period ends; and gone with its connection, whether the client hangs up
//! or the engine stops.

use std::time::Duration;

use bw_app::Engine;
use bw_core::api::{Id, Request};
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::request::RequestContext;
use serde_json::json;
use tokio::time::Instant;

use crate::support::{HANGING, Peer, QUIETING, URL};

/// A peer whose engine allows one connection to example.com, held by a
/// job's probe that never returns, and that job.
async fn busy_host() -> (Peer, JobId) {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"0123456789");
    peer.ok("settings.patch", json!({ "connections.per_host": 1 }))
        .await;
    let added = peer
        .ok("job.add", json!({ "inputs": [HANGING], "onDuplicate": "add" }))
        .await;
    let id = added["jobs"][0]["id"]
        .as_str()
        .expect("an id")
        .parse()
        .expect("a job id");
    idle().await;
    assert_eq!(peer.protocol.probes(), 1, "the job never probed");
    (peer, id)
}

/// Returns once every task waits for time or for the test: paused time
/// moves on only then.
async fn idle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

fn probe(id: i64) -> Request {
    Request::new(Id::Number(id), "job.probe", json!({ "input": URL }))
}

async fn send(peer: &mut Peer, request: &Request) {
    peer.send_raw(&serde_json::to_vec(request).expect("request"))
        .await;
}

/// Frees the host and probes it once more, without a connection: had the
/// probe sent before survived, it would have gone first.
async fn free_and_probe(engine: &Engine, hanging: JobId) {
    engine.pause(hanging).await.expect("pause");
    let input = Locator::parse(URL).expect("test URL");
    let probed = engine.probe(input, RequestContext::default()).await;
    assert!(probed.is_ok(), "{probed:?}");
}

#[tokio::test(start_paused = true)]
async fn a_probe_waiting_for_a_busy_host_holds_up_no_later_call() {
    let (mut peer, _) = busy_host().await;
    let pause = Request::new(Id::Number(101), "job.pause", json!({ "ids": [] }));

    send(&mut peer, &probe(100)).await;
    send(&mut peer, &pause).await;
    let first = peer.receive().await;
    let second = peer.receive().await;

    assert_eq!(first.id, Some(Id::Number(101)), "{first:?}");
    assert_eq!(second.id, Some(Id::Number(100)), "{second:?}");
}

#[tokio::test(start_paused = true)]
async fn a_probe_answers_connections_in_use_once_it_has_waited_five_seconds() {
    let (mut peer, _) = busy_host().await;

    let asked = Instant::now();
    let in_use = peer.call("job.probe", json!({ "input": URL })).await;

    assert_eq!(asked.elapsed(), Duration::from_secs(5));
    let error = in_use.error.expect("connections in use");
    assert_eq!(
        (error.code, error.data),
        (1503, json!({ "kind": "connections_in_use", "limit": "host" }))
    );
    assert_eq!(peer.protocol.probes(), 1, "the probe was sent");
}

#[tokio::test(start_paused = true)]
async fn a_probe_of_a_quiet_host_answers_host_busy_with_its_end() {
    let mut peer = Peer::ready().await;
    let quieting = peer.call("job.probe", json!({ "input": QUIETING })).await;
    assert!(quieting.error.is_some(), "{quieting:?}");

    let busy = peer.call("job.probe", json!({ "input": URL })).await;

    let error = busy.error.expect("host busy");
    assert_eq!(
        (error.code, error.data),
        (1504, json!({ "kind": "host_busy", "retryAt": 1_700_000_030 }))
    );
    assert_eq!(peer.protocol.probes(), 1, "the probe was sent");
}

#[tokio::test(start_paused = true)]
async fn a_probe_ends_as_its_client_hangs_up() {
    let (mut peer, hanging) = busy_host().await;
    send(&mut peer, &probe(100)).await;
    // Answered once the probe before it is on its way.
    peer.ok("job.pause", json!({ "ids": [] })).await;
    let (engine, protocol) = (peer.engine.clone(), peer.protocol.clone());
    drop(peer);
    // The server reads the hang-up before the engine frees the host.
    idle().await;

    free_and_probe(&engine, hanging).await;

    assert_eq!(protocol.probes(), 2, "the probe outlived its connection");
}

#[tokio::test(start_paused = true)]
async fn a_probe_ends_as_the_engine_stops_serving() {
    let (mut peer, hanging) = busy_host().await;
    send(&mut peer, &probe(100)).await;

    let stopping = peer.call("engine.shutdown", json!(null)).await;
    assert!(stopping.error.is_none(), "{stopping:?}");
    // The server reads the stop before the engine frees the host.
    idle().await;
    free_and_probe(&peer.engine, hanging).await;

    assert_eq!(peer.protocol.probes(), 2, "the probe outlived the server");
}
