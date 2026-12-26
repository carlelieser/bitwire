//! The fake's `job.checkDuplicates`: one row per input, in order, as the
//! engine answers it, against the downloads the fake holds.

use bw_core::api::job::JobView;
use serde_json::{Value, json};

pub fn of(params: &Value, jobs: &[JobView]) -> Value {
    let inputs: Vec<&str> = params["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let rows: Vec<Value> = inputs
        .iter()
        .enumerate()
        .map(|(at, input)| row(&inputs[..at], input, jobs))
        .collect();
    json!({ "duplicates": rows })
}

fn row(earlier: &[&str], input: &str, jobs: &[JobView]) -> Value {
    if let Some(of) = earlier.iter().position(|seen| *seen == input) {
        return json!({ "kind": "repeat", "of": of });
    }
    match jobs.iter().find(|job| job.input == input) {
        Some(job) => json!({
            "kind": "existing",
            "job": job.id,
            "state": serde_json::to_value(job.state).expect("a state"),
        }),
        None => json!({ "kind": "fresh" }),
    }
}
