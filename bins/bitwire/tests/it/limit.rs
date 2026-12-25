//! `limit` against a fake engine: the speed it sends, what it prints, and
//! what it refuses before the engine is asked.

use crate::support::library::{Held, night_queue};
use crate::support::schema::{violations_of_cli, violations_of_result};
use serde_json::{Value, json};

fn held() -> Held {
    Held::start(Vec::new(), 100)
}

#[tokio::test]
async fn a_speed_is_sent_in_bytes_per_second() {
    let held = held();
    let speeds = [
        ("5M", 5_000_000_u64),
        ("5MB", 5_000_000),
        ("512Ki", 524_288),
        ("2MiB/s", 2_097_152),
        ("1.5G", 1_500_000_000),
        ("10k", 10_000),
        ("1.5Ki", 1_536),
        ("2mB", 2_000_000),
        ("5", 5_000_000),
        ("0.5", 500_000),
        ("5B", 5),
    ];

    for (text, bytes) in speeds {
        let ran = held.bitwire(&["limit", text]).await;

        assert_eq!(ran.code, 0, "{text}: {}", ran.err);
        assert_eq!(
            held.seen.params_of("engine.setLimits").pop(),
            Some(json!({ "download": bytes })),
            "{text}"
        );
    }
}

#[tokio::test]
async fn setting_prints_the_limit_and_off_removes_it() {
    let held = held();

    let set = held.bitwire(&["limit", "5M"]).await;
    let off = held.bitwire(&["limit", "off"]).await;

    assert_eq!(
        (set.code, set.out.as_str(), set.err.as_str()),
        (0, "Limit set to 4.8 MiB/s\n", "")
    );
    assert_eq!(
        (off.code, off.out.as_str(), off.err.as_str()),
        (0, "Limit removed\n", "")
    );
    assert_eq!(
        held.seen.params_of("engine.setLimits")[1],
        json!({ "download": null })
    );
}

#[tokio::test]
async fn off_is_read_in_either_case() {
    let held = held();

    let ran = held.bitwire(&["limit", "OFF"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Limit removed\n"));
    assert_eq!(
        held.seen.params_of("engine.setLimits"),
        [json!({ "download": null })]
    );
}

#[tokio::test]
async fn a_queues_limit_goes_through_queue_update() {
    let held = held();

    let set = held.bitwire(&["limit", "5M", "--queue", "Night"]).await;
    let off = held.bitwire(&["limit", "off", "--queue", "night"]).await;

    assert_eq!(set.out, "Limit of queue night set to 4.8 MiB/s\n");
    assert_eq!(off.out, "Limit of queue night removed\n");
    assert_eq!(
        held.seen.params_of("queue.update"),
        [
            json!({ "id": night_queue(), "downloadLimit": 5_000_000 }),
            json!({ "id": night_queue(), "downloadLimit": null }),
        ]
    );
    assert!(held.seen.params_of("engine.setLimits").is_empty());
}

#[tokio::test]
async fn no_speed_prints_every_limit() {
    let held = held();

    let ran = held.bitwire(&["limit"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    assert_eq!(
        ran.out,
        "LIMIT          SPEED\nall downloads  4.8 MiB/s\nqueue Default  unlimited\nqueue night    1.0 MiB/s\n"
    );
}

#[tokio::test]
async fn no_speed_with_a_queue_prints_that_queue() {
    let held = held();

    let ran = held.bitwire(&["limit", "--queue", "night"]).await;

    assert_eq!(ran.out, "LIMIT        SPEED\nqueue night  1.0 MiB/s\n");
}

#[tokio::test]
async fn json_prints_the_engines_answer_or_the_limits_document() {
    let held = held();

    let set = held.bitwire(&["limit", "5M", "--json"]).await;
    let shown = held.bitwire(&["limit", "--json"]).await;

    let answer: Value = serde_json::from_str(&set.out).expect("JSON");
    assert_eq!(
        violations_of_result("engine.setLimits", &answer),
        Vec::<String>::new()
    );
    let document: Value = serde_json::from_str(&shown.out).expect("JSON");
    assert_eq!(document["download"], 5_000_000);
    assert_eq!(document["queues"][1]["name"], "night");
    assert_eq!(document["queues"][1]["downloadLimit"], 1_048_576);
    assert_eq!(violations_of_cli("limit", &document), Vec::<String>::new());
}

#[tokio::test]
async fn json_with_a_queue_leaves_out_the_engines_limit() {
    let held = held();

    let ran = held.bitwire(&["limit", "--queue", "night", "--json"]).await;

    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_cli("limit", &document), Vec::<String>::new());
    assert!(document.get("download").is_none(), "{document}");
    assert_eq!(document["queues"][0]["name"], "night");
}

#[tokio::test]
async fn a_speed_that_is_none_exits_2_before_the_engine_is_asked() {
    let held = held();

    for text in ["fast", "5X", "-5M", "M", "1.2.3M"] {
        let ran = held.bitwire(&["limit", text]).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{text}");
        assert_eq!(
            ran.err,
            format!(
                "error: '{text}' is not a speed\nhint: give a number with a unit per second, such as 5M or 512Ki, or off.\n"
            ),
            "{text}"
        );
    }
    assert!(held.seen.params_of("engine.setLimits").is_empty());
}

#[tokio::test]
async fn a_queue_that_does_not_exist_exits_2() {
    let held = held();

    let ran = held.bitwire(&["limit", "5M", "--queue", "nowhere"]).await;

    assert_eq!(ran.code, 2);
    assert_eq!(
        ran.err,
        "error: no queue named nowhere\nhint: run 'bitwire queue ls' to list them.\n"
    );
}

#[tokio::test]
async fn a_lower_case_b_is_refused_as_bits_with_the_speed_in_bytes() {
    let held = held();
    let speeds = [
        ("5Mb", "5M or 5MB"),
        ("512kib", "512Ki or 512KiB"),
        ("1.5Gb/s", "1.5G or 1.5GB"),
    ];

    for (text, fix) in speeds {
        let ran = held.bitwire(&["limit", text]).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{text}");
        assert_eq!(
            ran.err,
            format!(
                "error: '{text}' is not a speed\nhint: Bitwire's speeds are in bytes: use {fix}, or off.\n"
            )
        );
    }
    assert!(held.seen.params_of("engine.setLimits").is_empty());
}

#[tokio::test]
async fn a_limit_of_0_is_refused_before_the_engine_is_asked() {
    let held = held();

    for text in ["0", "0.0", "0M", "0.0KiB"] {
        let ran = held.bitwire(&["limit", text]).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{text}");
        assert_eq!(
            ran.err,
            "error: a limit of 0 would stop every download\n\
             hint: use 'bitwire limit off' to remove the limit, or 'bitwire pause' to stop downloads.\n"
        );
    }
    assert!(held.seen.params_of("engine.setLimits").is_empty());
}

#[tokio::test]
async fn a_speed_below_one_byte_per_second_is_refused_before_the_engine_is_asked() {
    let held = held();

    for text in [
        "0.5B",
        "0.000001K",
        "0.0000001",
        "0.0000000000001",
        "0.00000000000001K",
    ] {
        let ran = held.bitwire(&["limit", text]).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{text}");
        assert_eq!(
            ran.err,
            format!(
                "error: '{text}' is below 1 B/s\nhint: give at least 1 B/s, or off to remove the limit.\n"
            )
        );
    }
    assert!(held.seen.params_of("engine.setLimits").is_empty());
}

#[tokio::test]
async fn a_number_too_large_for_a_limit_is_out_of_range() {
    let held = held();

    for text in ["101G", "99999999999999999999"] {
        let ran = held.bitwire(&["limit", text]).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{text}");
        assert_eq!(
            ran.err,
            format!("error: '{text}' is out of range\nhint: give a speed of at most 100 GB/s, or off.\n")
        );
    }
    assert!(held.seen.params_of("engine.setLimits").is_empty());
}

/// The views `queue.list` answers with, as the OpenRPC schema has them.
fn queue_view_schema() -> Value {
    let text = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/bitwire-rpc.json"));
    let root: Value = serde_json::from_str(text).expect("JSON");
    root["components"]["schemas"]["QueueView"].clone()
}

/// `schema` without the keywords that only describe.
fn rules_of(schema: &Value) -> Value {
    match schema {
        Value::Object(keywords) => keywords
            .iter()
            .filter(|(keyword, _)| !["description", "format", "title"].contains(&keyword.as_str()))
            .map(|(keyword, rule)| (keyword.clone(), rules_of(rule)))
            .collect(),
        other => other.clone(),
    }
}

#[tokio::test]
async fn the_limits_document_holds_its_queues_as_queue_list_does() {
    let text = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/cli/limit.json"));
    let document: Value = serde_json::from_str(text).expect("JSON");

    assert_eq!(
        rules_of(&document["properties"]["queues"]["items"]),
        rules_of(&queue_view_schema())
    );
}
