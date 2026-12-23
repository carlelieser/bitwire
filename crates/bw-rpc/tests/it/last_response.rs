//! `job.get` with `include: ["request"]` (ARCHITECTURE §9.2): the method,
//! and the status and redacted headers of the job's last probe, once it
//! was probed.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL};

const SECRET: &str = "c00k1e-s3cret";

async fn request_of(peer: &mut Peer, id: &Value) -> Value {
    let fetched = peer
        .ok("job.get", json!({ "id": id, "include": ["request"] }))
        .await;
    assert!(
        !fetched.to_string().contains(SECRET),
        "job.get shows the secret: {fetched}"
    );
    fetched["request"].clone()
}

#[tokio::test(start_paused = true)]
async fn a_probed_job_shows_its_method_and_redacted_response() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"twelve bytes");
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let id = peer.ok("job.add", json!({ "inputs": [URL] })).await["jobs"][0]["id"].clone();
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == "complete" {
            break;
        }
    }
    let request = request_of(&mut peer, &id).await;

    assert_eq!(request["method"], "GET");
    let response = &request["lastResponse"];
    assert_eq!(response["status"], 206);
    let headers = response["headers"].as_array().expect("headers");
    let named = |name: &str| headers.iter().find(|header| header["name"] == name).cloned();
    assert_eq!(
        named("content-type").expect("content-type")["value"],
        "application/octet-stream"
    );
    assert_eq!(named("set-cookie"), Some(json!({ "name": "set-cookie" })));
}

#[tokio::test(start_paused = true)]
async fn a_job_not_probed_has_a_method_and_no_response() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"twelve bytes");
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    let id = peer.ok("job.add", json!({ "inputs": [URL] })).await["jobs"][0]["id"].clone();

    let request = request_of(&mut peer, &id).await;

    assert_eq!(request["method"], "GET", "the link alone decides the method");
    assert!(request.get("lastResponse").is_none(), "{request}");
}
