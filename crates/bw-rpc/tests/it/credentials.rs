//! Credentials over RPC (F-2.6): `job.add` takes them shared and per
//! entry, and from a link's user name and password, which leave the link;
//! `job.get` with `include: ["request"]` names their scheme alone;
//! `job.update` replaces and clears them; refusals name where they are and
//! no result, event, or error shows a user name, password, or token.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL, options_only};

const BODY: &[u8] = b"twelve bytes";
const SECRETS: [&str; 3] = ["ann-us3r", "pa55-s3cret", "t0ken-s3cret"];
const PLAIN: &str = "http://example.com/file.bin";
const OTHER_SITE: &str = "https://example.com:8443/file.bin";

fn assert_hidden(what: &str, value: &Value) {
    let text = value.to_string();
    for secret in SECRETS {
        assert!(!text.contains(secret), "{what} shows {secret}: {text}");
    }
}

fn password() -> Value {
    json!({ "scheme": "password", "userName": "ann-us3r", "password": "pa55-s3cret" })
}

/// A peer whose default queue is paused, so jobs stay as they were added.
async fn held() -> Peer {
    let mut peer = Peer::ready().await;
    for url in [URL, OTHER_SITE] {
        peer.serve(url, BODY);
    }
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    let kinds = json!({ "kinds": ["job.added", "job.updated"] });
    peer.ok("events.subscribe", kinds).await;
    peer
}

async fn request_view(peer: &mut Peer, id: &Value) -> Value {
    let fetched = peer
        .ok("job.get", json!({ "id": id, "include": ["request", "log"] }))
        .await;
    assert_hidden("job.get", &fetched);
    options_only(fetched["request"].clone())
}

fn refused(error: Option<bw_core::api::RpcError>, path: &str) {
    let error = error.expect("refused");
    assert_eq!(error.code, 1104, "{path}");
    let data = json!({ "kind": "invalid_input", "field": "credentials", "path": path });
    assert_eq!(error.data, data);
    assert_hidden("the refusal", &json!(error.message));
}

#[tokio::test(start_paused = true)]
async fn credentials_are_named_by_scheme_and_replaced_or_cleared() {
    let mut peer = held().await;
    let options = json!({ "credentials": password() });
    let added = peer
        .ok("job.add", json!({ "inputs": [URL], "options": options }))
        .await;
    assert_hidden("job.add", &added);
    let id = added["jobs"][0]["id"].clone();
    assert_hidden("job.added", &peer.notification_named("job.added").await);

    let view = request_view(&mut peer, &id).await;
    assert_eq!(
        view,
        json!({ "credentials": { "scheme": "password", "allowUnencrypted": false } })
    );
    let bearer = json!({ "scheme": "bearer", "token": "t0ken-s3cret" });
    let updated = peer
        .ok("job.update", json!({ "id": id, "credentials": bearer }))
        .await;
    assert_hidden("job.update", &updated);
    assert_hidden("job.updated", &peer.notification_named("job.updated").await);
    let view = request_view(&mut peer, &id).await;
    assert_eq!(view["credentials"]["scheme"], "bearer");
    peer.ok("job.update", json!({ "id": id, "credentials": null }))
        .await;
    assert_eq!(request_view(&mut peer, &id).await, json!({}));
    assert_hidden("job.list", &peer.ok("job.list", json!({})).await);
}

#[tokio::test(start_paused = true)]
async fn a_link_login_moves_into_the_credentials_and_out_of_the_link() {
    let mut peer = held().await;
    let link = "https://ann-us3r:pa55-s3cret@example.com/file.bin";

    let added = peer.ok("job.add", json!({ "inputs": [link] })).await;

    assert_hidden("job.add", &added);
    assert_hidden("job.added", &peer.notification_named("job.added").await);
    let id = added["jobs"][0]["id"].clone();
    let fetched = peer.ok("job.get", json!({ "id": id })).await;
    assert_eq!(fetched["input"], URL);
    let view = request_view(&mut peer, &id).await;
    assert_eq!(
        view,
        json!({ "credentials": { "scheme": "password", "allowUnencrypted": false } }),
        "an https link's login never goes over http"
    );
    assert_hidden("job.list", &peer.ok("job.list", json!({})).await);
    let refresh = json!({ "id": id, "input": link });
    let error = peer
        .call("job.refreshSource", refresh)
        .await
        .error
        .expect("refused");
    assert_eq!(error.code, 1104);
    assert_hidden("the refusal", &json!(error.message));
}

#[tokio::test(start_paused = true)]
async fn refusals_name_the_credentials_and_quote_no_value() {
    let mut peer = held().await;
    let shared = |credentials: Value, inputs: Value| json!({ "inputs": inputs, "options": { "credentials": credentials } });
    let colon = json!({ "scheme": "password", "userName": "ann-us3r:x", "password": "pa55-s3cret" });
    let spaced = json!({ "scheme": "bearer", "token": "t0ken-s3cret x" });
    let entry = json!([{ "input": URL, "options": { "credentials": colon } }]);
    let adds = [
        (shared(password(), json!([PLAIN])), "options.credentials"),
        (
            shared(password(), json!([URL, OTHER_SITE])),
            "options.credentials",
        ),
        (
            json!({ "inputs": entry }),
            "inputs[0].options.credentials.userName",
        ),
        (shared(spaced.clone(), json!([URL])), "options.credentials.token"),
    ];
    for (params, path) in adds {
        refused(peer.call("job.add", params).await.error, path);
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
    let probe = json!({ "input": PLAIN, "options": { "credentials": password() } });
    refused(peer.call("job.probe", probe).await.error, "options.credentials");
    let id = peer.ok("job.add", json!({ "inputs": [URL] })).await["jobs"][0]["id"].clone();
    let update = json!({ "id": id, "credentials": spaced });
    refused(peer.call("job.update", update).await.error, "credentials.token");
}

#[tokio::test(start_paused = true)]
async fn a_link_login_with_a_colon_is_refused_at_the_link() {
    let mut peer = held().await;
    let link = "https://ann-us3r%3Ax:pa55-s3cret@example.com/file.bin";
    let cases = [
        (json!({ "inputs": [link] }), "inputs[0]"),
        (json!({ "inputs": [URL, { "input": link }] }), "inputs[1].input"),
    ];
    for (params, path) in cases {
        refused(peer.call("job.add", params).await.error, path);
    }
    refused(
        peer.call("job.probe", json!({ "input": link })).await.error,
        "input",
    );
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}
