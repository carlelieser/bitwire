//! Rows of `job.add` with an add key, and reading what an add answered.

use serde_json::{Value, json};

use super::Peer;

pub const KEY: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f0";
pub const OTHER_KEY: &str = "00112233445566778899AABBCCDDEEFF";
pub const OTHER: &str = "https://example.com/other.bin";

/// A row of `input` under `key`, with an option of its own.
pub fn keyed(input: &str, key: &str) -> Value {
    json!({ "input": input, "key": key, "options": { "maxConnections": 4 } })
}

/// The result of an add, or `null` when it was refused, so a refusal
/// fails the assertion that reads it.
pub async fn answer(peer: &mut Peer, params: Value) -> Value {
    peer.call("job.add", params).await.result.unwrap_or_default()
}

/// The data of an add's refusal, if it was refused.
pub async fn refusal(peer: &mut Peer, params: Value) -> Option<Value> {
    peer.call("job.add", params).await.error.map(|error| error.data)
}

/// The refusal of the key at `inputs[row]`.
pub fn refused_key(row: usize) -> Option<Value> {
    let path = format!("inputs[{row}].key");
    Some(json!({ "kind": "invalid_params", "field": "key", "path": path }))
}

pub async fn job_count(peer: &mut Peer) -> Option<usize> {
    peer.ok("job.list", json!({})).await["jobs"]
        .as_array()
        .map(Vec::len)
}
