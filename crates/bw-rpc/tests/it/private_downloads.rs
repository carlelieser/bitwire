//! `job.add`'s `private` (FEATURES F-7.3): shared by the call, or an
//! entry's own in its `options`, which wins; every view of the job says
//! `isPrivate`, absent for an ordinary one; `job.update` cannot change it.

use bw_core::api::ErrorKind;
use serde_json::{Value, json};

use crate::support::{Peer, URL};

const BODY: &[u8] = b"twelve bytes";
const OTHER: &str = "https://example.com/other.bin";

/// A peer whose default queue is paused, so jobs stay as they were added.
async fn held() -> Peer {
    let mut peer = Peer::ready().await;
    for url in [URL, OTHER] {
        peer.serve(url, BODY);
    }
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    peer
}

async fn is_private(peer: &mut Peer, id: &Value) -> Value {
    let job = peer.ok("job.get", json!({ "id": id })).await;
    job.get("isPrivate").cloned().unwrap_or(Value::Null)
}

#[tokio::test(start_paused = true)]
async fn a_private_add_reads_back_private_in_get_and_list() {
    let mut peer = held().await;

    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL], "options": { "private": true } }),
        )
        .await;

    let id = added["jobs"][0]["id"].clone();
    assert_eq!(added["jobs"][0]["isPrivate"], json!(true));
    assert_eq!(is_private(&mut peer, &id).await, json!(true));
    let listed = peer.ok("job.list", json!({})).await;
    assert_eq!(listed["jobs"][0]["isPrivate"], json!(true));
}

#[tokio::test(start_paused = true)]
async fn an_entrys_own_private_wins_over_the_shared_one() {
    let mut peer = held().await;
    let inputs = json!([
        { "input": URL, "options": { "private": false } },
        OTHER,
    ]);

    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": inputs, "options": { "private": true } }),
        )
        .await;

    let own = is_private(&mut peer, &added["jobs"][0]["id"]).await;
    let shared = is_private(&mut peer, &added["jobs"][1]["id"]).await;
    assert_eq!([own, shared], [Value::Null, json!(true)]);
}

#[tokio::test(start_paused = true)]
async fn an_add_without_private_is_ordinary() {
    let mut peer = held().await;
    let inputs = json!([URL, { "input": OTHER, "options": { "private": true } }]);

    let added = peer.ok("job.add", json!({ "inputs": inputs })).await;

    let shared = is_private(&mut peer, &added["jobs"][0]["id"]).await;
    let own = is_private(&mut peer, &added["jobs"][1]["id"]).await;
    assert_eq!([shared, own], [Value::Null, json!(true)]);
}

#[tokio::test(start_paused = true)]
async fn job_update_cannot_change_private() {
    let mut peer = held().await;
    let added = peer.ok("job.add", json!({ "inputs": [URL] })).await;
    let id = added["jobs"][0]["id"].clone();

    let refused = peer
        .call("job.update", json!({ "id": id, "private": true }))
        .await;

    let error = refused.error.expect("refused");
    assert_eq!(error.code, ErrorKind::InvalidParams.code());
    assert_eq!(is_private(&mut peer, &id).await, Value::Null);
}

const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";

/// The refusal of `job.add` for `params`, which adds nothing.
async fn refusal(params: Value) -> Value {
    let mut peer = held().await;
    let error = peer.call("job.add", params).await.error.expect("refused");
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
    assert_eq!(error.code, ErrorKind::InvalidParams.code());
    error.data
}

/// A private torrent is refused at the `private` that asked for it (A11),
/// apart from the torrent gate, whose refusal names inputs, not a path.
#[tokio::test(start_paused = true)]
async fn a_torrent_shared_private_is_refused_at_options_private() {
    let params = json!({ "inputs": [URL, MAGNET], "options": { "private": true } });

    let data = refusal(params).await;

    assert_eq!(data["path"], json!("options.private"));
}

#[tokio::test(start_paused = true)]
async fn a_torrent_entrys_own_private_is_refused_at_its_path() {
    let inputs = json!([URL, { "input": MAGNET, "options": { "private": true } }]);

    let data = refusal(json!({ "inputs": inputs })).await;

    assert_eq!(data["path"], json!("inputs[1].options.private"));
}
