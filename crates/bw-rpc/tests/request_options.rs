//! `job.add`'s request options: accepted, never reported back, and refused
//! with the option they are about, or where they went wrong, without
//! quoting a secret.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL};

const BODY: &[u8] = b"twelve bytes";
const COOKIE: &str = "session=c00k1e-s3cret";
const TOKEN: &str = "Bearer t0ken-s3cret";

fn options() -> Value {
    json!({
        "cookies": COOKIE,
        "headers": [{ "name": "Authorization", "value": TOKEN }],
        "userAgent": "Mozilla/5.0 (X11; Linux x86_64)",
        "referrer": "https://example.com/page",
    })
}

fn assert_hidden(what: &str, value: &Value) {
    let text = value.to_string();
    assert!(!text.contains("c00k1e-s3cret"), "{what} shows the cookie: {text}");
    assert!(!text.contains("t0ken-s3cret"), "{what} shows the header: {text}");
}

#[tokio::test(start_paused = true)]
async fn request_options_are_accepted_and_never_reported_back() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;

    let added = peer
        .ok("job.add", json!({ "inputs": [URL], "options": options() }))
        .await;
    let id = added["jobs"][0]["id"].clone();
    loop {
        let event = peer.notification_named("job.state").await;
        assert_hidden("job.state", &event);
        if event["id"] == id && event["job"]["state"] == "complete" {
            break;
        }
    }

    assert_hidden("job.add", &added);
    let fetched = peer
        .ok(
            "job.get",
            json!({ "id": id, "include": ["segments", "connections"] }),
        )
        .await;
    assert_hidden("job.get", &fetched);
    assert_hidden("job.list", &peer.ok("job.list", json!({})).await);
}

#[tokio::test(start_paused = true)]
async fn a_refused_option_names_its_field_and_adds_nothing() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let refusals = [
        (
            json!({ "headers": [{ "name": "Range", "value": TOKEN }] }),
            "headers",
        ),
        (
            json!({ "headers": [{ "name": "X-Token", "value": format!("{TOKEN}\r\n") }] }),
            "headers",
        ),
        (json!({ "cookies": format!("{COOKIE}\n") }), "cookies"),
        (json!({ "userAgent": "" }), "userAgent"),
        (json!({ "referrer": "ftp://example.com/" }), "referrer"),
    ];

    for (options, field) in refusals {
        let response = peer
            .call("job.add", json!({ "inputs": [URL], "options": options }))
            .await;

        let error = response.error.expect("refused");
        assert_eq!(error.code, 1104, "{options}");
        assert_eq!(error.data, json!({ "kind": "invalid_input", "field": field }));
        assert_hidden("the refusal", &json!(error.message));
    }
    let listed = peer.ok("job.list", json!({})).await;
    assert_eq!(listed["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_refused_header_is_named_by_its_place_not_its_name() {
    let mut peer = Peer::ready().await;
    let refused = [
        ("X-N4me-S3cret", format!("{TOKEN}\n")),
        ("Range", TOKEN.to_owned()),
        ("Cookie", TOKEN.to_owned()),
        ("If-None-Match", TOKEN.to_owned()),
        ("X N4me S3cret", TOKEN.to_owned()),
    ];

    for (name, value) in refused {
        let headers = json!([{ "name": "X-Fine", "value": "ok" }, { "name": name, "value": value }]);
        let params = json!({ "inputs": [URL], "options": { "headers": headers } });
        let error = peer.call("job.add", params).await.error.expect("refused");

        assert!(error.message.contains("headers[1]"), "{}", error.message);
        assert!(!error.message.contains(name), "{}", error.message);
        assert_hidden("the refusal", &json!(error.message));
    }
}

#[tokio::test(start_paused = true)]
async fn a_locked_keychain_refuses_the_add_as_unavailable_credentials() {
    let mut peer = Peer::ready().await;
    peer.credentials.set_unavailable(true);

    let response = peer
        .call("job.add", json!({ "inputs": [URL], "options": options() }))
        .await;

    let error = response.error.expect("refused");
    assert_eq!(error.code, 1301);
    assert_eq!(
        error.data,
        json!({
            "kind": "storage",
            "error": { "kind": "storage", "detail": "credentials_unavailable" },
        })
    );
    assert_hidden("the refusal", &json!(error.message));
    let listed = peer.ok("job.list", json!({})).await;
    assert_eq!(listed["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn malformed_options_are_refused_by_where_they_are_without_quoting_them() {
    let mut peer = Peer::ready().await;
    let malformed = [
        (json!({ "headers": TOKEN }), "`options.headers` is not valid"),
        (json!({ "cookies": [COOKIE] }), "`options.cookies` is not valid"),
        (
            json!({ "headers": [{ "name": "Authorization", "value": [TOKEN] }] }),
            "`options.headers[0].value` is not valid",
        ),
        (
            json!({ "headers": [{ "value": TOKEN }] }),
            "`options.headers[0]` lacks the field `name`",
        ),
    ];

    for (options, message) in malformed {
        let response = peer
            .call("job.add", json!({ "inputs": [URL], "options": options }))
            .await;

        let error = response.error.expect("refused");
        assert_eq!(error.code, -32602, "{options}");
        assert_eq!(error.message, message);
    }
    let response = peer.call("job.add", json!(TOKEN)).await;
    assert_eq!(
        response.error.expect("refused").message,
        "the params are not valid"
    );
}

#[tokio::test(start_paused = true)]
async fn a_skipped_duplicate_says_its_options_were_not_applied_and_makes_no_key() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let first = peer.ok("job.add", json!({ "inputs": [URL] })).await;

    let refused = peer
        .call("job.add", json!({ "inputs": [URL], "options": options() }))
        .await;
    let skipped = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL], "options": options(), "onDuplicate": "skip" }),
        )
        .await;

    assert_eq!(refused.error.expect("a duplicate").data["kind"], "duplicate");
    assert_eq!(skipped["jobs"], json!([]));
    assert_eq!(skipped["skipped"][0]["id"], first["jobs"][0]["id"]);
    assert_eq!(peer.credentials.names(), Vec::<String>::new(), "no key was made");
    assert_eq!(skipped["requestOptionsNotApplied"], true);
    let plain = peer
        .ok("job.add", json!({ "inputs": [URL], "onDuplicate": "skip" }))
        .await;
    assert_eq!(plain.get("requestOptionsNotApplied"), None);
}

#[tokio::test(start_paused = true)]
async fn secrets_given_once_are_refused_for_inputs_on_more_than_one_origin() {
    let mut peer = Peer::ready().await;
    let other_origins = [
        "https://elsewhere.example/file.bin",
        "http://example.com/file.bin",
        "https://example.com:8443/file.bin",
        "magnet:?xt=urn:btih:c12fe1c06bba254a9dc9f519b335aa7c1367a88a",
    ];
    let secrets = [
        (json!({ "cookies": COOKIE }), "cookies"),
        (
            json!({ "headers": [{ "name": "Authorization", "value": TOKEN }] }),
            "headers",
        ),
    ];

    for other in other_origins {
        for (options, field) in &secrets {
            let params = json!({ "inputs": [URL, other], "options": options });
            let error = peer.call("job.add", params).await.error.expect("refused");

            assert_eq!(error.code, 1104, "{other} {options}");
            assert_eq!(error.data, json!({ "kind": "invalid_input", "field": field }));
            assert_hidden("the refusal", &json!(error.message));
            assert!(!error.message.contains("example"), "{}", error.message);
        }
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
    assert_eq!(peer.credentials.names(), Vec::<String>::new(), "no key was made");
}

#[tokio::test(start_paused = true)]
async fn secrets_are_kept_for_inputs_on_one_origin_and_the_rest_for_any() {
    let mut peer = Peer::ready().await;
    let same_origin = ["https://example.com/a.bin", "https://EXAMPLE.com:443/b.bin"];
    let spread = ["https://example.com/c.bin", "http://example.com:8080/d.bin"];
    let public = json!({ "userAgent": "Mozilla/5.0", "referrer": "https://example.com/page" });
    for url in same_origin.iter().chain(&spread) {
        peer.serve(url, BODY);
    }

    let kept = peer
        .ok("job.add", json!({ "inputs": same_origin, "options": options() }))
        .await;
    let spread = peer
        .ok("job.add", json!({ "inputs": spread, "options": public }))
        .await;

    assert_eq!(kept["jobs"].as_array().map(Vec::len), Some(2));
    assert_eq!(spread["jobs"].as_array().map(Vec::len), Some(2));
}
