//! `job.refreshSource` keeps a job's saved cookies and headers on their
//! origin: a link on another origin is `invalid_input` naming the saved
//! option to clear, never a value, and changes nothing; once `job.update`
//! clears them the link moves.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL};

const COOKIE: &str = "session=c00k1e-s3cret";
const TOKEN: &str = "Bearer t0ken-s3cret";
/// The same host on another port: another origin.
const OTHER_SITE: &str = "https://example.com:8443/file.bin";

/// Adds `URL`, never served, with `options`, and waits for it to fail.
async fn failed_with(peer: &mut Peer, options: Value) -> Value {
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let params = json!({ "inputs": [URL], "options": options });
    let id = peer.ok("job.add", params).await["jobs"][0]["id"].clone();
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == "failed" {
            return id;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_link_on_another_origin_is_refused_while_secrets_are_saved() {
    let headers = json!([{ "name": "Authorization", "value": TOKEN }]);
    let saved = [
        (json!({ "cookies": COOKIE, "headers": headers }), "cookies"),
        (json!({ "headers": headers }), "headers"),
    ];
    for (options, field) in saved {
        let mut peer = Peer::ready().await;
        let id = failed_with(&mut peer, options).await;

        let refresh = json!({ "id": id, "input": OTHER_SITE });
        let error = peer
            .call("job.refreshSource", refresh)
            .await
            .error
            .expect("refused");

        assert_eq!(error.code, 1104);
        let data = json!({ "kind": "invalid_input", "field": field, "path": field });
        assert_eq!(error.data, data);
        assert!(!error.message.contains("s3cret"), "{}", error.message);
        let job = peer.ok("job.get", json!({ "id": id })).await;
        assert_eq!((&job["input"], &job["state"]), (&json!(URL), &json!("failed")));
    }
}

#[tokio::test(start_paused = true)]
async fn cleared_secrets_let_the_link_move_with_the_user_agent() {
    let mut peer = Peer::ready().await;
    let options = json!({ "cookies": COOKIE, "userAgent": "Mozilla/5.0" });
    let id = failed_with(&mut peer, options).await;
    peer.ok("job.update", json!({ "id": id, "cookies": null })).await;

    let refresh = json!({ "id": id, "input": OTHER_SITE });
    let refreshed = peer.ok("job.refreshSource", refresh).await;

    assert_eq!(refreshed["input"], OTHER_SITE);
    let fetched = peer
        .ok("job.get", json!({ "id": id, "include": ["request"] }))
        .await;
    assert_eq!(fetched["request"]["userAgent"], "Mozilla/5.0", "{fetched}");
    assert_eq!(fetched["request"].get("cookies"), None, "{fetched}");
}
