//! `listRecent`, `getSettings`, and `setSiteRule` pass their params and the
//! engine's answer through; the engine refuses what its bounds refuse.

use bw_core::api::ErrorKind;
use serde_json::json;

use crate::support::{Port, Setup, chromium};

async fn connected(setup: &Setup) -> Port {
    let mut port = Port::start(setup.host(chromium()));
    port.ask(json!({ "type": "hello", "protocol": 1 })).await;
    port
}

#[tokio::test]
async fn list_recent_passes_its_limit_and_the_answer_through() {
    let setup = Setup::new();
    setup.engine.result("capture.listRecent", json!({ "jobs": [] }));
    let mut port = connected(&setup).await;

    let reply = port.ask(json!({ "type": "listRecent", "limit": 3 })).await;

    assert_eq!(reply["result"], json!({ "jobs": [] }));
    assert_eq!(
        setup.engine.seen("capture.listRecent"),
        vec![json!({ "limit": 3 })]
    );
    port.close().await;
}

#[tokio::test]
async fn list_recent_without_a_limit_asks_for_none() {
    let setup = Setup::new();
    let mut port = connected(&setup).await;

    port.ask(json!({ "type": "listRecent" })).await;

    assert_eq!(
        setup.engine.seen("capture.listRecent"),
        vec![json!({ "limit": null })]
    );
    port.close().await;
}

#[tokio::test]
async fn a_limit_past_the_engine_s_refusal_passes_through() {
    let setup = Setup::new();
    setup.engine.refuse(
        "capture.listRecent",
        ErrorKind::InvalidParams,
        "capture.listRecent takes at most 50 jobs",
    );
    let mut port = connected(&setup).await;

    let reply = port.ask(json!({ "type": "listRecent", "limit": 51 })).await;

    assert_eq!(reply["error"]["kind"], "invalid_params");
    assert_eq!(
        reply["error"]["message"],
        "capture.listRecent takes at most 50 jobs"
    );
    port.close().await;
}

#[tokio::test]
async fn get_settings_passes_the_answer_through() {
    let setup = Setup::new();
    let settings = json!({ "minSize": "1MiB", "siteRules": [], "dialog": "when_needed" });
    setup.engine.result("capture.getSettings", settings.clone());
    let mut port = connected(&setup).await;

    let reply = port.ask(json!({ "type": "getSettings" })).await;

    assert_eq!(reply["result"], settings);
    assert_eq!(setup.engine.seen("capture.getSettings"), vec![json!({})]);
    port.close().await;
}

#[tokio::test]
async fn set_site_rule_passes_the_site_and_rule_through() {
    let setup = Setup::new();
    setup
        .engine
        .result("capture.setSiteRule", json!({ "siteRules": [] }));
    let mut port = connected(&setup).await;

    port.ask(json!({ "type": "setSiteRule", "site": "example.com", "rule": "never" }))
        .await;
    port.ask(json!({ "type": "setSiteRule", "site": "other.org", "rule": "default" }))
        .await;

    assert_eq!(
        setup.engine.seen("capture.setSiteRule"),
        vec![
            json!({ "site": "example.com", "rule": "never" }),
            json!({ "site": "other.org", "rule": "default" }),
        ]
    );
    port.close().await;
}
