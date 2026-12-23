//! Cookies and headers given once in `job.add` reach one origin only: the
//! inputs that take them, those whose entry does not replace them, must
//! share one, and a refusal adds nothing and makes no key. An entry's own
//! secrets go only to its own input; the user agent and referrer go
//! anywhere.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL};

const BODY: &[u8] = b"twelve bytes";
const COOKIE: &str = "session=c00k1e-s3cret";
const TOKEN: &str = "Bearer t0ken-s3cret";
const SAME_SITE: &str = "https://example.com/other.bin";
/// The same host on another port: another origin.
const OTHER_SITE: &str = "https://example.com:8443/file.bin";

fn cookies() -> Value {
    json!({ "cookies": COOKIE })
}

fn headers() -> Value {
    json!({ "headers": [{ "name": "Authorization", "value": TOKEN }] })
}

fn refusal(field: &str) -> Value {
    json!({ "kind": "invalid_input", "field": field, "path": format!("options.{field}") })
}

/// A peer whose default queue is paused, so jobs stay as they were added.
async fn held() -> Peer {
    let mut peer = Peer::ready().await;
    for url in [URL, SAME_SITE, OTHER_SITE] {
        peer.serve(url, BODY);
    }
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    peer
}

async fn assert_nothing_added(peer: &mut Peer) {
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
    assert_eq!(peer.credentials.names(), Vec::<String>::new(), "no key was made");
}

#[tokio::test(start_paused = true)]
async fn secrets_given_once_are_refused_for_inputs_on_more_than_one_origin() {
    let mut peer = held().await;
    let other_origins = [
        "https://elsewhere.example/file.bin",
        "http://example.com/file.bin",
        OTHER_SITE,
        "magnet:?xt=urn:btih:c12fe1c06bba254a9dc9f519b335aa7c1367a88a",
    ];
    let both = json!({ "cookies": COOKIE, "headers": headers()["headers"] });
    let secrets = [(cookies(), "cookies"), (headers(), "headers"), (both, "cookies")];

    for other in other_origins {
        for (options, field) in &secrets {
            let params = json!({ "inputs": [URL, other], "options": options });
            let error = peer.call("job.add", params).await.error.expect("refused");

            assert_eq!(error.code, 1104, "{other} {options}");
            assert_eq!(error.data, refusal(field), "{other} {options}");
            let message = &error.message;
            assert!(
                !message.contains("s3cret") && !message.contains("example"),
                "{message}"
            );
        }
    }
    assert_nothing_added(&mut peer).await;
}

#[tokio::test(start_paused = true)]
async fn secrets_are_kept_for_inputs_on_one_origin_and_the_rest_for_any() {
    let mut peer = held().await;
    let same_origin = [URL, "https://EXAMPLE.com:443/b.bin"];
    let public = json!({ "userAgent": "Mozilla/5.0", "referrer": "https://example.com/page" });
    let secret = json!({ "cookies": COOKIE, "headers": headers()["headers"] });

    let kept = peer
        .ok("job.add", json!({ "inputs": same_origin, "options": secret }))
        .await;
    let spread = peer
        .ok(
            "job.add",
            json!({ "inputs": [SAME_SITE, OTHER_SITE], "options": public }),
        )
        .await;

    assert_eq!(kept["jobs"].as_array().map(Vec::len), Some(2));
    assert_eq!(spread["jobs"].as_array().map(Vec::len), Some(2));
}

#[tokio::test(start_paused = true)]
async fn an_entry_that_replaces_a_shared_secret_does_not_take_it() {
    let mut peer = held().await;
    let both = json!({ "cookies": COOKIE, "headers": headers()["headers"] });
    let keeps_headers = json!([URL, { "input": OTHER_SITE, "options": { "cookies": null } }]);

    let error = peer
        .call("job.add", json!({ "inputs": keeps_headers, "options": both }))
        .await
        .error
        .expect("refused");
    assert_eq!(
        error.data,
        refusal("headers"),
        "the other site still takes the headers"
    );
    assert_nothing_added(&mut peer).await;

    for own in [json!(null), json!("evil=own")] {
        let other = json!({ "input": OTHER_SITE, "options": { "cookies": own, "headers": [] } });
        let params = json!({ "inputs": [URL, SAME_SITE, other], "options": both, "onDuplicate": "add" });
        let added = peer.ok("job.add", params).await;

        let id = &added["jobs"][2]["id"];
        let fetched = peer
            .ok("job.get", json!({ "id": id, "include": ["request"] }))
            .await;
        let request = &fetched["request"];
        assert_ne!(request["cookies"]["names"], json!(["session"]), "{request}");
        assert_eq!(request.get("headerNames"), None, "{request}");
    }
}
