//! Request options after `job.add` over RPC: `job.get` with `include:
//! ["request"]` names them without a value, `job.update` replaces and
//! clears them, `job.probe` and `job.update` refuse with the option's
//! field, and no result, event, or error shows a secret.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL, options_only};

const BODY: &[u8] = b"twelve bytes";
const SECRETS: [&str; 4] = ["c00k1e-s3cret", "t0ken-s3cret", "n3w-s3cret", "pr1vate-page"];

fn assert_hidden(what: &str, value: &Value) {
    let text = value.to_string();
    for secret in SECRETS {
        assert!(!text.contains(secret), "{what} shows {secret}: {text}");
    }
}

/// A peer with one paused job that has every request option.
async fn with_job() -> (Peer, Value) {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let options = json!({
        "cookies": "session=c00k1e-s3cret; theme=dark",
        "headers": [{ "name": "Authorization", "value": "Bearer t0ken-s3cret" }],
        "userAgent": "Agent/1",
        "referrer": "https://example.com/pr1vate-page?sig=abc#top",
        "maxConnections": 3,
    });
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    let added = peer
        .ok("job.add", json!({ "inputs": [URL], "options": options }))
        .await;
    assert_hidden("job.add", &added);
    assert_eq!(added["jobs"][0]["maxConnections"], 3);
    let id = added["jobs"][0]["id"].clone();
    (peer, id)
}

async fn request_view(peer: &mut Peer, id: &Value) -> Value {
    let fetched = peer
        .ok("job.get", json!({ "id": id, "include": ["request"] }))
        .await;
    assert_hidden("job.get with the request", &fetched);
    options_only(fetched["request"].clone())
}

#[tokio::test(start_paused = true)]
async fn the_request_view_names_options_without_their_values() {
    let (mut peer, id) = with_job().await;

    let view = request_view(&mut peer, &id).await;

    assert_eq!(
        view,
        json!({
            "userAgent": "Agent/1",
            "referrerOrigin": "https://example.com",
            "headerNames": ["Authorization"],
            "cookies": { "count": 2, "names": ["session", "theme"] },
        })
    );
    let plain = peer.ok("job.get", json!({ "id": id })).await;
    assert!(plain.get("request").is_none(), "only with the include");
}

#[tokio::test(start_paused = true)]
async fn an_update_replaces_and_clears_without_showing_a_secret() {
    let (mut peer, id) = with_job().await;
    peer.ok("events.subscribe", json!({ "kinds": ["job.updated"] }))
        .await;

    let updated = peer
        .ok(
            "job.update",
            json!({
                "id": id,
                "cookies": "session=n3w-s3cret",
                "headers": [],
                "referrer": null,
                "maxConnections": null,
            }),
        )
        .await;

    assert_hidden("job.update", &updated);
    assert!(updated.get("maxConnections").is_none(), "back to the default");
    let event = peer.notification_named("job.updated").await;
    assert_hidden("job.updated", &event);
    assert_eq!(event["job"]["id"], id);
    let view = request_view(&mut peer, &id).await;
    assert_eq!(
        view,
        json!({
            "userAgent": "Agent/1",
            "cookies": { "count": 1, "names": ["session"] },
        })
    );
    assert_hidden("job.list", &peer.ok("job.list", json!({})).await);
    let cleared = json!({ "id": id, "cookies": null, "userAgent": null });
    peer.ok("job.update", cleared).await;
    assert_eq!(request_view(&mut peer, &id).await, json!({}));
}

#[tokio::test(start_paused = true)]
async fn refusals_name_the_field_and_quote_no_value() {
    let (mut peer, id) = with_job().await;
    let header = |value: &str| json!([{ "name": "X-Token", "value": value }]);
    let updates = [
        (
            json!({ "headers": header("n3w-s3cret\r\n") }),
            ("headers", "headers[0].value"),
        ),
        (json!({ "cookies": "n3w-s3cret\n" }), ("cookies", "cookies")),
        (json!({ "userAgent": " " }), ("userAgent", "userAgent")),
        (
            json!({ "referrer": "ftp://n3w-s3cret.example/" }),
            ("referrer", "referrer"),
        ),
        (
            json!({ "maxConnections": 33 }),
            ("maxConnections", "maxConnections"),
        ),
    ];

    for (mut change, (field, path)) in updates {
        change["id"] = id.clone();
        let response = peer.call("job.update", change.clone()).await;
        let error = response.error.expect("refused");
        assert_eq!(error.code, 1104, "{change}");
        let data = json!({ "kind": "invalid_input", "field": field, "path": path });
        assert_eq!(error.data, data);
        assert_hidden("the refusal", &json!(error.message));
    }
    let probe = json!({ "input": URL, "options": { "headers": header("t0ken-s3cret\n") } });
    let error = peer.call("job.probe", probe).await.error.expect("refused");
    let data = json!({ "kind": "invalid_input", "field": "headers", "path": "options.headers[0].value" });
    assert_eq!(error.data, data);
    assert_hidden("the probe's refusal", &json!(error.message));
    let view = request_view(&mut peer, &id).await;
    assert_eq!(view["cookies"]["names"], json!(["session", "theme"]), "unchanged");
}

#[tokio::test(start_paused = true)]
async fn a_probe_accepts_request_options() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let options = json!({ "cookies": "session=c00k1e-s3cret", "userAgent": "Agent/1" });

    let probe = peer
        .ok("job.probe", json!({ "input": URL, "options": options }))
        .await;

    assert_hidden("job.probe", &probe);
    assert_eq!(probe["size"], BODY.len());
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}
