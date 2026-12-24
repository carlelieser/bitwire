//! The bounds of `job.add`'s plugin values (PLUGINS §7.5 "Bounds", A-138):
//! at most 1 key in an entry's `answers`, 16 in an entry's or the call's
//! `stepOptions`, 64 fields in one section's values, and each value at
//! most 4,096 characters, counted as Unicode scalar values, or 1,000
//! items. Past a bound is `invalid_params` with `data.path` where it is.

use serde_json::{Map, Value, json};

use crate::support::{Peer, URL};

const RESOLVER: &str = "plugin:dev.example.releases/main";
const STEP: &str = "plugin:dev.example.releases/unpack";
/// An astral character: one scalar value, two UTF-16 units, four bytes.
const EMOJI: &str = "\u{1F600}";

/// `count` extensions, each with `values`.
fn extensions(count: usize, values: &Value) -> Value {
    let map: Map<String, Value> = (0..count)
        .map(|n| (format!("plugin:dev.example.p{n}/main"), values.clone()))
        .collect();
    Value::Object(map)
}

/// One entry of `URL` whose `map` is `values`.
fn entry(map: &str, values: Value) -> Value {
    json!({ "inputs": [{ "input": URL, map: values }] })
}

/// One entry whose answers give the resolver's `field` as `value`.
fn answered(field: &str, value: Value) -> Value {
    entry("answers", json!({ RESOLVER: { field: value } }))
}

fn at_field(map: &str, key: &str, field: &str) -> String {
    format!(r#"{map}["{key}"]["{field}"]"#)
}

/// Asserts that `params` are refused at `path` and add nothing.
async fn assert_refused_at(peer: &mut Peer, params: Value, path: &str) {
    let error = peer.call("job.add", params).await.error.expect("refused");

    assert_eq!(error.data, json!({ "kind": "invalid_params", "path": path }));
    assert_eq!(peer.ok("job.counts", json!({})).await["all"], json!(0));
}

/// Asserts that `params` add their job, though an earlier one has its input.
async fn assert_taken(peer: &mut Peer, mut params: Value) {
    params["onDuplicate"] = json!("add");
    let added = peer.call("job.add", params).await;

    assert!(added.error.is_none(), "{:?}", added.error);
}

#[tokio::test(start_paused = true)]
async fn two_keys_in_an_entrys_answers_are_refused_at_the_map() {
    let mut peer = Peer::ready().await;
    let two = extensions(2, &json!({ "a": "b" }));

    assert_refused_at(&mut peer, entry("answers", two), "inputs[0].answers").await;
}

#[tokio::test(start_paused = true)]
async fn seventeen_step_options_keys_are_refused_in_an_entry_and_in_the_call() {
    let mut peer = Peer::ready().await;
    let many = extensions(17, &json!({ "a": "b" }));
    let call = json!({ "inputs": [URL], "options": { "stepOptions": many } });

    assert_refused_at(
        &mut peer,
        entry("stepOptions", many.clone()),
        "inputs[0].stepOptions",
    )
    .await;
    assert_refused_at(&mut peer, call, "options.stepOptions").await;
    let sixteen = extensions(16, &json!({ "a": "b" }));
    let call = json!({ "inputs": [URL], "options": { "stepOptions": sixteen } });
    assert_taken(&mut peer, call).await;
    assert_taken(
        &mut peer,
        entry("stepOptions", extensions(16, &json!({ "a": "b" }))),
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_value_of_4096_emoji_is_taken_and_one_of_4097_refused() {
    let mut peer = Peer::ready().await;
    let path = at_field("inputs[0].answers", RESOLVER, "token");

    assert_refused_at(&mut peer, answered("token", json!(EMOJI.repeat(4_097))), &path).await;
    assert_taken(&mut peer, answered("token", json!(EMOJI.repeat(4_096)))).await;
}

#[tokio::test(start_paused = true)]
async fn a_list_of_1000_items_is_taken_and_one_of_1001_refused() {
    let mut peer = Peer::ready().await;
    let items = |count: usize| json!((0..count).map(|n| n.to_string()).collect::<Vec<_>>());
    let path = at_field("inputs[0].answers", RESOLVER, "names");

    assert_refused_at(&mut peer, answered("names", items(1_001)), &path).await;
    assert_taken(&mut peer, answered("names", items(1_000))).await;
}

#[tokio::test(start_paused = true)]
async fn a_valid_answers_map_of_40_kib_is_taken() {
    let mut peer = Peer::ready().await;
    let fields: Map<String, Value> = (0..41)
        .map(|n| (format!("f{n}"), json!("x".repeat(1_000))))
        .collect();

    assert_taken(&mut peer, entry("answers", json!({ RESOLVER: fields }))).await;
}

#[tokio::test(start_paused = true)]
async fn a_malformed_extension_or_too_many_fields_is_refused_where_it_is() {
    let mut peer = Peer::ready().await;
    let fields: Map<String, Value> = (0..65).map(|n| (format!("f{n}"), json!("v"))).collect();
    let malformed = json!({ "plugin:Dev.Example/main": { "a": "b" } });
    let crowded = json!({ STEP: fields });

    assert_refused_at(&mut peer, entry("answers", malformed), "inputs[0].answers").await;
    let path = format!(r#"inputs[0].stepOptions["{STEP}"]"#);
    assert_refused_at(&mut peer, entry("stepOptions", crowded), &path).await;
}

#[tokio::test(start_paused = true)]
async fn a_map_of_1000_items_is_taken_and_one_of_1001_refused() {
    let mut peer = Peer::ready().await;
    let entries = |count: usize| {
        let map: Map<String, Value> = (0..count).map(|n| (n.to_string(), json!("v"))).collect();
        Value::Object(map)
    };
    let path = at_field("inputs[0].answers", RESOLVER, "names");

    assert_refused_at(&mut peer, answered("names", entries(1_001)), &path).await;
    assert_taken(&mut peer, answered("names", entries(1_000))).await;
}

#[tokio::test(start_paused = true)]
async fn list_items_and_map_keys_and_values_hold_4096_characters() {
    let mut peer = Peer::ready().await;
    let path = at_field("inputs[0].answers", RESOLVER, "names");
    let shapes: [fn(String) -> Value; 3] = [
        |text| json!([text]),
        |text| json!({ text: "v" }),
        |text| json!({ "k": text }),
    ];

    for shape in shapes {
        let over = answered("names", shape(EMOJI.repeat(4_097)));
        assert_refused_at(&mut peer, over, &path).await;
    }
    for shape in shapes {
        assert_taken(&mut peer, answered("names", shape(EMOJI.repeat(4_096)))).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_section_of_64_fields_is_taken() {
    let mut peer = Peer::ready().await;
    let fields: Map<String, Value> = (0..64).map(|n| (format!("f{n}"), json!("v"))).collect();

    assert_taken(&mut peer, entry("answers", json!({ RESOLVER: fields }))).await;
}
