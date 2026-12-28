//! A capture goes to `job.add` and a probe to `job.probe`, with the request
//! options checked against bw-core's bounds before either reaches the engine.

use bw_core::api::ErrorKind;
use serde_json::{Value, json};

use crate::support::{Port, Setup, chromium};

const URL: &str = "https://example.com/a.bin";
const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

async fn connected(setup: &Setup) -> Port {
    let mut port = Port::start(setup.host(chromium()));
    port.ask(json!({ "type": "hello", "protocol": 1 })).await;
    port
}

#[tokio::test]
async fn a_capture_goes_to_job_add_with_its_name_key_and_options() {
    let setup = Setup::new();
    setup.engine.result(
        "job.add",
        json!({ "ids": ["01JTEST000000000000000000A"], "addedCount": 1 }),
    );
    let mut port = connected(&setup).await;

    let reply = port
        .ask(json!({
            "type": "capture",
            "inputs": [{ "input": URL, "name": "a.bin" }],
            "options": {
                "cookies": "session=abc",
                "headers": [{ "name": "X-A", "value": "b" }],
                "userAgent": "Agent/1",
                "referrer": "https://example.com/page",
            },
            "key": KEY,
        }))
        .await;

    assert_eq!(reply["result"]["ids"], json!(["01JTEST000000000000000000A"]));
    assert_eq!(
        setup.engine.seen("job.add"),
        vec![json!({
            "inputs": [{ "input": URL, "name": "a.bin", "key": KEY }],
            "options": {
                "cookies": "session=abc",
                "headers": [{ "name": "X-A", "value": "b" }],
                "userAgent": "Agent/1",
                "referrer": "https://example.com/page",
            },
        })]
    );
    port.close().await;
}

#[tokio::test]
async fn a_capture_without_options_sends_none() {
    let setup = Setup::new();
    let mut port = connected(&setup).await;

    port.ask(json!({ "type": "capture", "inputs": [{ "input": URL }] }))
        .await;

    assert_eq!(
        setup.engine.seen("job.add"),
        vec![json!({ "inputs": [{ "input": URL }], "options": {} })]
    );
    port.close().await;
}

#[tokio::test]
async fn a_capture_past_the_bounds_is_refused_before_the_engine() {
    let setup = Setup::new();
    let mut port = connected(&setup).await;
    let headers: Vec<Value> = (0..65)
        .map(|n| json!({ "name": format!("X-{n}"), "value": "v" }))
        .collect();

    let too_many = port
        .ask(json!({
            "type": "capture",
            "inputs": [{ "input": URL }],
            "options": { "headers": headers },
        }))
        .await;
    let too_big = port
        .ask(json!({
            "type": "capture",
            "inputs": [{ "input": URL }],
            "options": { "userAgent": "u".repeat(70_000) },
        }))
        .await;
    let bad_referrer = port
        .ask(json!({
            "type": "capture",
            "inputs": [{ "input": URL }],
            "options": { "referrer": "ftp://example.com" },
        }))
        .await;

    for reply in [too_many, too_big, bad_referrer] {
        assert_eq!(reply["error"]["kind"], "invalid");
    }
    assert!(setup.engine.seen("job.add").is_empty());
    port.close().await;
}

#[tokio::test]
async fn an_engine_refusal_of_a_capture_passes_through() {
    let setup = Setup::new();
    setup
        .engine
        .refuse("job.add", ErrorKind::Duplicate, "a download has this link");
    let mut port = connected(&setup).await;

    let reply = port
        .ask(json!({ "type": "capture", "inputs": [{ "input": URL }] }))
        .await;

    assert_eq!(reply["error"]["kind"], "duplicate");
    assert_eq!(reply["error"]["message"], "a download has this link");
    port.close().await;
}

#[tokio::test]
async fn a_probe_goes_to_job_probe_with_its_one_input() {
    let setup = Setup::new();
    setup.engine.result("job.probe", json!({ "hasRanges": true }));
    let mut port = connected(&setup).await;

    let reply = port
        .ask(json!({
            "type": "probe",
            "inputs": [{ "input": URL }],
            "options": { "cookies": "session=abc" },
        }))
        .await;

    assert_eq!(reply["result"], json!({ "hasRanges": true }));
    assert_eq!(
        setup.engine.seen("job.probe"),
        vec![json!({ "input": URL, "options": { "cookies": "session=abc" } })]
    );
    port.close().await;
}

#[tokio::test]
async fn a_probe_of_more_than_one_input_is_refused() {
    let setup = Setup::new();
    let mut port = connected(&setup).await;

    let reply = port
        .ask(json!({
            "type": "probe",
            "inputs": [{ "input": URL }, { "input": "https://example.com/b.bin" }],
        }))
        .await;

    assert_eq!(reply["error"]["kind"], "invalid");
    assert!(setup.engine.seen("job.probe").is_empty());
    port.close().await;
}
