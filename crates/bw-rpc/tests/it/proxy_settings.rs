use crate::support::Peer;
use bw_core::api::ErrorKind;
use bw_core::api::settings::KEYS_WITHOUT_DEFAULT;
use serde_json::{Value, json};

async fn refused(peer: &mut Peer, patch: Value) -> (Value, String) {
    let response = peer.call("settings.patch", patch).await;
    let error = response.error.expect("refused");
    (error.data, error.message)
}

#[tokio::test(start_paused = true)]
async fn a_key_without_a_default_is_absent_while_unset() {
    let mut peer = Peer::ready().await;

    let settings = peer.ok("settings.get", json!(null)).await;

    for key in KEYS_WITHOUT_DEFAULT {
        assert!(settings.get(key).is_none(), "{key}: {settings}");
    }
    assert_eq!(settings["proxy.manual.type"], "http");
    assert_eq!(settings["proxy.remote_dns"], true);
}

#[tokio::test(start_paused = true)]
async fn the_old_key_names_are_unknown() {
    let mut peer = Peer::ready().await;

    let old_names = [
        json!({ "proxy.manual.kind": "socks5" }),
        json!({ "proxy.manual.remote_dns": false }),
    ];
    for old in old_names {
        let response = peer.call("settings.patch", old.clone()).await;
        let kind = response.error.as_ref().and_then(|error| error.kind());
        assert_eq!(kind, Some(ErrorKind::InvalidParams), "{old}");
    }
    let patched = peer
        .ok("settings.patch", json!({ "proxy.manual.type": "socks5" }))
        .await;
    assert_eq!(patched["proxy.manual.type"], "socks5");
}

#[tokio::test(start_paused = true)]
async fn manual_mode_without_its_host_or_port_names_the_missing_key() {
    let mut peer = Peer::ready().await;
    let without_host = json!({ "proxy.mode": "manual", "proxy.manual.port": 8080 });
    let without_port = json!({ "proxy.mode": "manual", "proxy.manual.host": "proxy.example" });

    let (host, message) = refused(&mut peer, without_host).await;
    let (port, _) = refused(&mut peer, without_port).await;

    let named = |field: &str| json!({ "kind": "invalid_input", "field": field });
    assert_eq!(host, named("proxy.manual.host"));
    assert_eq!(port, named("proxy.manual.port"));
    assert!(
        message.starts_with("proxy.mode is manual without proxy.manual.host"),
        "{message}"
    );
}

#[tokio::test(start_paused = true)]
async fn resolve_for_follows_the_manual_proxy_and_the_bypass_list() {
    let mut peer = Peer::ready().await;

    let direct = peer
        .ok("proxy.resolveFor", json!({ "url": "https://github.com/x" }))
        .await;
    assert_eq!(direct, json!({ "kind": "direct" }));

    peer.ok(
        "settings.patch",
        json!({ "proxy.mode": "manual", "proxy.manual.host": "proxy.example", "proxy.manual.port": 3128 }),
    )
    .await;
    let manual = peer
        .ok("proxy.resolveFor", json!({ "url": "https://github.com/x" }))
        .await;
    assert_eq!(
        manual,
        json!({ "kind": "manual", "type": "http", "host": "proxy.example", "port": 3128 })
    );

    peer.ok("settings.patch", json!({ "proxy.bypass": ["github.com"] }))
        .await;
    let bypassed = peer
        .ok("proxy.resolveFor", json!({ "url": "https://github.com/x" }))
        .await;
    assert_eq!(bypassed, json!({ "kind": "direct" }));
}

#[tokio::test(start_paused = true)]
async fn a_blocked_port_names_the_port_key() {
    let mut peer = Peer::ready().await;

    let (data, message) = refused(&mut peer, json!({ "proxy.manual.port": 25 })).await;

    assert_eq!(
        data,
        json!({ "kind": "invalid_input", "field": "proxy.manual.port" })
    );
    assert_eq!(message, "proxy.manual.port is on the blocked-port list");
}
