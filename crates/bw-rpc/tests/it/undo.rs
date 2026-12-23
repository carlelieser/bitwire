use crate::support;

use crate::support::{HANGING, Peer, URL};
use bw_core::api::ErrorKind;
use serde_json::{Value, json};

fn error_kind(response: &bw_core::api::Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

async fn add(peer: &mut Peer, input: &str) -> Value {
    let result = peer.ok("job.add", json!({ "inputs": [input] })).await;
    result["jobs"][0]["id"].clone()
}

async fn finished(peer: &mut Peer) -> Value {
    peer.serve(URL, b"twelve bytes");
    peer.ok("events.subscribe", json!({ "kinds": ["job.state", "job.added"] }))
        .await;
    let id = add(peer, URL).await;
    peer.notification_named("job.added").await;
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == "complete" {
            return id;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn undo_brings_back_a_removed_job_and_its_trashed_file() {
    let mut peer = Peer::ready().await;
    let id = finished(&mut peer).await;
    let file = support::folder().join("file.bin");
    let removed = peer
        .ok("job.remove", json!({ "ids": [id], "deleteData": true }))
        .await;
    assert!(peer.storage.trashed(&file).is_some(), "the file was not trashed");

    let restored = peer.ok("job.restore", json!({ "undo": removed["undo"] })).await;
    let added = peer.notification_named("job.added").await;

    assert_eq!(restored["jobs"][0]["id"], id);
    assert_eq!(restored["jobs"][0]["state"], "complete");
    assert_eq!(restored["filesNotRestored"], json!([]));
    assert_eq!(added["job"]["id"], id);
    assert_eq!(peer.storage.file(&file).as_deref(), Some(&b"twelve bytes"[..]));
    let again = peer.call("job.restore", json!({ "undo": removed["undo"] })).await;
    assert_eq!(error_kind(&again), Some(ErrorKind::NotFound));
    let error = again.error.expect("error");
    assert_eq!(error.message, "that removal is final now");
    assert_eq!(error.data, json!({ "kind": "not_found" }));
}

#[tokio::test(start_paused = true)]
async fn cancelled_and_forgotten_jobs_leave_no_undo() {
    let mut peer = Peer::ready().await;
    let cancelled = add(&mut peer, HANGING).await;
    let forgotten = add(&mut peer, "https://example.com/hang/other.bin").await;

    let removed = peer.ok("job.remove", json!({ "ids": [cancelled] })).await;
    let forgot = peer.ok("job.forget", json!({ "ids": [forgotten] })).await;

    assert_eq!(removed["removed"], json!([cancelled]));
    assert_eq!(removed.get("undo"), None);
    assert_eq!(forgot.get("undo"), None);
}

#[tokio::test(start_paused = true)]
async fn an_undo_id_must_be_one() {
    let mut peer = Peer::ready().await;

    let refused = peer.call("job.restore", json!({ "undo": "soon" })).await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidParams));
    assert_eq!(
        refused.error.expect("error").message,
        r#""soon" is not an undo id"#
    );
}
