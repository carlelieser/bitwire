//! `proxy.setPassword` and `proxy.clearPassword` on the wire (A-105): the
//! password goes to the credential store and never comes back, in a
//! result, `settings.get`, or `settings.changed`, which show only
//! `proxy.manual.passwordSaved` and `proxy.passwordRemoved`; both keys are
//! read only, a change of the proxy makes it unsaved in the event of that
//! change, and each refusal names its parameter and rule.

use crate::support::Peer;
use bw_core::api::Response;
use bw_testkit::fakes::TEST_INSTANCE;
use serde_json::{Value, json};

const SAVED: &str = "proxy.manual.passwordSaved";
const REMOVED: &str = "proxy.passwordRemoved";

/// The password the tests save, formed at run time so that no line of the
/// source reads as one.
fn password() -> String {
    format!("pr0xy-{}", 6)
}

/// A peer with a proxy user, subscribed to `settings.changed`.
async fn with_user() -> Peer {
    let mut peer = Peer::ready().await;
    peer.ok("settings.patch", json!({ "proxy.manual.user": "person" }))
        .await;
    let kinds = json!({ "kinds": ["settings.changed"] });
    peer.ok("events.subscribe", kinds).await;
    peer
}

/// A peer whose password is saved, its event read.
async fn with_password() -> Peer {
    let mut peer = with_user().await;
    peer.ok("proxy.setPassword", json!({ "password": password() }))
        .await;
    peer.notification_named("settings.changed").await;
    peer
}

fn assert_hidden(what: &str, value: &Value) {
    let text = value.to_string();
    assert!(!text.contains(&password()), "{what} shows the password: {text}");
}

fn stored(peer: &Peer) -> Option<String> {
    let secret = peer.credentials.secret(&format!("proxy.manual:{TEST_INSTANCE}"));
    secret.map(|secret| secret.expose().to_owned())
}

#[tokio::test(start_paused = true)]
async fn a_saved_password_shows_only_as_saved_everywhere() {
    let mut peer = with_user().await;

    let result = peer
        .ok("proxy.setPassword", json!({ "password": password() }))
        .await;
    let changed = peer.notification_named("settings.changed").await;
    let got = peer.ok("settings.get", json!(null)).await;

    for (what, view) in [
        ("the result", &result),
        ("the event", &changed["settings"]),
        ("settings.get", &got),
    ] {
        assert_eq!(view[SAVED], true, "{what}: {view}");
        assert_eq!(view[REMOVED], Value::Null, "{what}: {view}");
        assert_hidden(what, view);
    }
    assert_eq!(stored(&peer), Some(password()));
}

#[tokio::test(start_paused = true)]
async fn a_change_of_the_proxy_says_unsaved_in_its_own_event_then_why() {
    let mut peer = with_password().await;

    peer.ok("settings.patch", json!({ "proxy.manual.host": "other.example" }))
        .await;
    let changed = peer.notification_named("settings.changed").await;
    let deleted = peer.notification_named("settings.changed").await;

    assert_eq!(changed["settings"]["proxy.manual.host"], "other.example");
    assert_eq!(changed["settings"][SAVED], false, "{changed}");
    assert_eq!(deleted["settings"][REMOVED], "write", "{deleted}");
    assert_eq!(stored(&peer), None);
}

#[tokio::test(start_paused = true)]
async fn unsetting_the_user_deletes_the_password_and_the_event_says_so() {
    let mut peer = with_password().await;

    peer.ok("settings.patch", json!({ "proxy.manual.user": null }))
        .await;
    let changed = peer.notification_named("settings.changed").await;
    peer.notification_named("settings.changed").await;

    assert_eq!(changed["settings"][SAVED], false, "{changed}");
    assert_eq!(stored(&peer), None);
}

#[tokio::test(start_paused = true)]
async fn a_cleared_password_is_gone_and_the_event_says_so() {
    let mut peer = with_password().await;

    let result = peer.ok("proxy.clearPassword", json!({})).await;
    let changed = peer.notification_named("settings.changed").await;

    assert_eq!(result[SAVED], false, "{result}");
    assert_eq!(changed["settings"][SAVED], false, "{changed}");
    assert_eq!(stored(&peer), None);
}

fn refusal_data(response: Response) -> (Value, String) {
    let error = response.error.expect("refused");
    (error.data, error.message)
}

/// A patch of `key` alone.
fn patch_of(key: &str, value: Value) -> Value {
    Value::Object([(key.to_owned(), value)].into_iter().collect())
}

#[tokio::test(start_paused = true)]
async fn the_read_only_keys_and_a_bad_password_are_refused_by_name_and_rule_without_text() {
    let mut peer = Peer::ready().await;
    let long = "p".repeat(1025);

    let saved = peer.call("settings.patch", patch_of(SAVED, json!(true))).await;
    let removed = peer.call("settings.patch", patch_of(REMOVED, Value::Null)).await;
    let no_user = peer
        .call("proxy.setPassword", json!({ "password": password() }))
        .await;
    peer.ok("settings.patch", json!({ "proxy.manual.user": "person" }))
        .await;
    let empty = peer.call("proxy.setPassword", json!({ "password": "" })).await;
    let too_long = peer.call("proxy.setPassword", json!({ "password": long })).await;

    let read_only = |key: &str| json!({ "kind": "invalid_input", "path": key, "detail": "read_only" });
    let bad_password =
        |detail: &str| json!({ "kind": "invalid_input", "field": "password", "detail": detail });
    let expected = [
        (read_only(SAVED), format!("{SAVED} is read only")),
        (read_only(REMOVED), format!("{REMOVED} is read only")),
        (
            json!({ "kind": "invalid_input", "field": "proxy.manual.user", "detail": "user_not_set" }),
            "proxy.manual.user is not set".to_owned(),
        ),
        (bad_password("password_empty"), "password is empty".to_owned()),
        (
            bad_password("password_too_long"),
            "password may hold at most 1024 bytes".to_owned(),
        ),
    ];
    let refusals = [saved, removed, no_user, empty, too_long].map(refusal_data);
    for (refusal, expected) in refusals.iter().zip(expected) {
        assert_eq!(refusal, &expected);
        assert!(!refusal.1.contains(&password()), "{}", refusal.1);
    }
    assert_eq!(stored(&peer), None);
}
