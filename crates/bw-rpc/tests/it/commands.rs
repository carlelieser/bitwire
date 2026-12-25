use crate::support::{HANGING, Peer, URL};
use bw_core::api::ErrorKind;
use serde_json::{Value, json};

const OTHER: &str = "https://example.com/other.bin";

async fn add(peer: &mut Peer, input: &str) -> Value {
    let added = peer
        .ok("job.add", json!({ "inputs": [input], "onDuplicate": "add" }))
        .await;
    added["jobs"][0]["id"].clone()
}

/// Waits for `id` to reach `state`, from a subscription opened earlier.
async fn wait_for_state(peer: &mut Peer, id: &Value, state: &str) {
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == *id && event["current"] == state {
            return;
        }
    }
}

async fn failed(peer: &mut Peer, input: &str) -> Value {
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let id = add(peer, input).await;
    wait_for_state(peer, &id, "failed").await;
    id
}

fn kind(response: &bw_core::api::Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

#[tokio::test(start_paused = true)]
async fn a_failed_job_is_retried_or_given_a_new_link() {
    let mut peer = Peer::ready().await;
    let missing = failed(&mut peer, URL).await;
    peer.serve(URL, b"twelve bytes");

    let retried = peer
        .ok("job.retry", json!({ "ids": [missing], "isRestart": true }))
        .await;

    assert_eq!(retried["jobs"][0]["state"], "queued");
    wait_for_state(&mut peer, &missing, "complete").await;
    let expired = add(&mut peer, OTHER).await;
    wait_for_state(&mut peer, &expired, "failed").await;
    let refreshed = peer
        .ok("job.refreshSource", json!({ "id": expired, "input": URL }))
        .await;
    assert_eq!(refreshed["input"], URL);
    wait_for_state(&mut peer, &expired, "complete").await;
}

#[tokio::test(start_paused = true)]
async fn a_failed_job_reports_the_engine_message() {
    let mut peer = Peer::ready().await;
    let missing = failed(&mut peer, URL).await;

    let job = peer.ok("job.get", json!({ "id": missing })).await;

    assert_eq!(
        job["error"],
        json!({ "kind": "http_status", "message": "404 not found" })
    );
}

#[tokio::test(start_paused = true)]
async fn get_includes_the_written_ranges_and_the_connections() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"twelve bytes");
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let id = add(&mut peer, URL).await;
    wait_for_state(&mut peer, &id, "complete").await;

    let plain = peer.ok("job.get", json!({ "id": id })).await;
    let detailed = peer
        .ok(
            "job.get",
            json!({ "id": id, "include": ["segments", "connections"] }),
        )
        .await;

    assert!(plain.get("segments").is_none());
    assert_eq!(detailed["segments"], json!({ "size": 12, "complete": [[0, 12]] }));
    assert_eq!(detailed["connections"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_started_job_says_whether_it_can_resume() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"twelve bytes");
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let id = add(&mut peer, URL).await;
    wait_for_state(&mut peer, &id, "complete").await;

    let job = peer.ok("job.get", json!({ "id": id })).await;

    assert_eq!(job["hasRanges"], true);
}

#[tokio::test(start_paused = true)]
async fn a_running_job_says_when_its_run_began() {
    let mut peer = Peer::ready().await;
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let id = add(&mut peer, HANGING).await;
    wait_for_state(&mut peer, &id, "starting").await;

    let job = peer.ok("job.get", json!({ "id": id })).await;

    assert!(job["startedAt"].is_i64(), "{job}");
    assert_eq!(job["elapsedSeconds"], 0);
}

#[tokio::test(start_paused = true)]
async fn jobs_are_renamed_reordered_and_forgotten() {
    let mut peer = Peer::ready().await;
    let first = add(&mut peer, HANGING).await;
    let second = add(&mut peer, HANGING).await;
    peer.ok("job.pause", json!({ "ids": [first, second] })).await;

    let renamed = peer
        .ok("job.update", json!({ "id": second, "name": "mine.bin" }))
        .await;
    assert_eq!(renamed["name"], "mine.bin");
    let moved = peer.ok("job.move", json!({ "ids": [second], "to": "top" })).await;
    let listed = peer.ok("job.list", json!(null)).await;
    let position = |id: &Value| {
        let jobs = listed["jobs"].as_array().expect("jobs");
        jobs.iter().find(|job| job["id"] == *id).expect("listed")["position"].clone()
    };
    assert_eq!(moved["jobs"][0]["position"], position(&second));
    assert!(position(&second).as_i64() < position(&first).as_i64());

    let forgotten = peer.ok("job.forget", json!({ "ids": [first] })).await;
    assert_eq!(forgotten["ids"], json!([first]));
    let gone = peer.call("job.get", json!({ "id": first })).await;
    assert_eq!(kind(&gone), Some(ErrorKind::NotFound));
}

#[tokio::test(start_paused = true)]
async fn every_job_is_paused_and_resumed_and_the_engine_asked_to_stop() {
    let mut peer = Peer::ready().await;
    let id = add(&mut peer, HANGING).await;

    let paused = peer.ok("engine.pauseAll", json!(null)).await;
    assert_eq!(paused["jobs"][0]["pausedReason"], "all");
    let resumed = peer.ok("engine.resumeAll", json!(null)).await;
    assert_eq!(resumed["jobs"][0]["id"], id);

    let stopping = peer.call("engine.shutdown", json!(null)).await;
    assert!(stopping.error.is_none(), "{stopping:?}");
    assert!(*peer.shutdown.borrow(), "shutdown was not requested");
}

#[tokio::test(start_paused = true)]
async fn bad_commands_are_refused_with_their_kind() {
    let mut peer = Peer::ready().await;
    let running = add(&mut peer, HANGING).await;
    let cases = [
        (
            "job.move",
            json!({ "ids": [running], "to": "top", "before": running }),
            ErrorKind::InvalidParams,
        ),
        ("job.move", json!({ "ids": [running] }), ErrorKind::InvalidParams),
        (
            "job.update",
            json!({ "id": running, "name": "a/b" }),
            ErrorKind::InvalidInput,
        ),
        (
            "job.get",
            json!({ "id": running, "include": ["everything"] }),
            ErrorKind::InvalidParams,
        ),
    ];
    for (method, params, expected) in cases {
        let refused = peer.call(method, params.clone()).await;
        assert_eq!(kind(&refused), Some(expected), "{method} {params}");
    }
    let retried = peer.ok("job.retry", json!({ "ids": [running] })).await;
    let not_failed = json!([{ "id": running, "reason": "not_allowed" }]);
    assert_eq!(
        retried["skipped"], not_failed,
        "a job a command does not fit is skipped"
    );
}

/// The kind and rule of a refusal of an unspecified address.
fn unspecified(response: bw_core::api::Response) -> (Option<ErrorKind>, Value) {
    let refused = kind(&response);
    let rule = response.error.map(|error| error.data["rule"].clone());
    (refused, rule.unwrap_or_default())
}

#[tokio::test(start_paused = true)]
async fn a_new_link_or_a_probe_to_an_unspecified_address_is_refused() {
    let mut peer = Peer::ready().await;
    let expired = failed(&mut peer, OTHER).await;
    let link = "http://0.0.0.0/file.bin";
    let expected = (
        Some(ErrorKind::UnsupportedLocator),
        json!({ "name": "unspecifiedAddress" }),
    );

    let refreshed = peer
        .call("job.refreshSource", json!({ "id": expired, "input": link }))
        .await;
    let probed = peer.call("job.probe", json!({ "input": link })).await;

    assert_eq!(unspecified(refreshed), expected, "job.refreshSource");
    assert_eq!(unspecified(probed), expected, "job.probe");
}
