//! `proxy.setPassword` and `proxy.clearPassword` on the wire (A-105 A2):
//! the password goes to the credential store and never comes back, in a
//! result, `settings.get`, or `settings.changed`, which show only
//! `proxy.manual.passwordSaved`; that key is read only, and unsetting the
//! user deletes the password in the change that unsets it.

use crate::support::Peer;
use serde_json::{Value, json};

const PASSWORD: &str = "pr0xy-pa55-s3cret";
const SAVED: &str = "proxy.manual.passwordSaved";

/// A peer with a proxy user, subscribed to `settings.changed`.
async fn with_user() -> Peer {
    let mut peer = Peer::ready().await;
    peer.ok("settings.patch", json!({ "proxy.manual.user": "person" }))
        .await;
    let kinds = json!({ "kinds": ["settings.changed"] });
    peer.ok("events.subscribe", kinds).await;
    peer
}

fn assert_hidden(what: &str, value: &Value) {
    let text = value.to_string();
    assert!(!text.contains(PASSWORD), "{what} shows the password: {text}");
}

fn stored(peer: &Peer) -> Option<String> {
    let secret = peer.credentials.secret("proxy.manual");
    secret.map(|secret| secret.expose().to_owned())
}

#[tokio::test(start_paused = true)]
async fn a_saved_password_shows_only_as_saved_everywhere() {
    let mut peer = with_user().await;

    let result = peer
        .ok("proxy.setPassword", json!({ "password": PASSWORD }))
        .await;
    let changed = peer.notification_named("settings.changed").await;
    let got = peer.ok("settings.get", json!(null)).await;

    for (what, view) in [
        ("the result", &result),
        ("the event", &changed["settings"]),
        ("settings.get", &got),
    ] {
        assert_eq!(view[SAVED], true, "{what}: {view}");
        assert_hidden(what, view);
    }
    assert_eq!(stored(&peer).as_deref(), Some(PASSWORD));
}

#[tokio::test(start_paused = true)]
async fn unsetting_the_user_deletes_the_password_and_the_event_says_so() {
    let mut peer = with_user().await;
    peer.ok("proxy.setPassword", json!({ "password": PASSWORD }))
        .await;
    peer.notification_named("settings.changed").await;

    peer.ok("settings.patch", json!({ "proxy.manual.user": null }))
        .await;
    let changed = peer.notification_named("settings.changed").await;

    assert_eq!(changed["settings"][SAVED], false, "{changed}");
    assert_eq!(stored(&peer), None);
}

#[tokio::test(start_paused = true)]
async fn a_cleared_password_is_gone() {
    let mut peer = with_user().await;
    peer.ok("proxy.setPassword", json!({ "password": PASSWORD }))
        .await;

    let result = peer.ok("proxy.clearPassword", json!({})).await;

    assert_eq!(result[SAVED], false, "{result}");
    assert_eq!(stored(&peer), None);
}

#[tokio::test(start_paused = true)]
async fn the_saved_flag_is_read_only_and_a_bad_password_is_refused_without_its_text() {
    let mut peer = with_user().await;
    let long = "p".repeat(1025);

    let flag = peer
        .call("settings.patch", json!({ "proxy.manual.passwordSaved": true }))
        .await;
    let empty = peer.call("proxy.setPassword", json!({ "password": "" })).await;
    let too_long = peer.call("proxy.setPassword", json!({ "password": long })).await;

    let refusals = [flag, empty, too_long].map(|response| response.error.expect("refused"));
    for refusal in &refusals {
        assert_eq!(
            refusal.data,
            json!({ "kind": "invalid_input" }),
            "{}",
            refusal.message
        );
        assert!(!refusal.message.contains("ppp"), "{}", refusal.message);
    }
    assert_eq!(refusals[0].message, "proxy.manual.passwordSaved is read only");
    assert_eq!(refusals[1].message, "password is empty");
    assert_eq!(refusals[2].message, "password may hold at most 1024 bytes");
    assert_eq!(stored(&peer), None);
}
