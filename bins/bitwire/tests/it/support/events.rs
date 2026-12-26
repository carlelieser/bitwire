//! The notifications a fake pushes when it answers `events.subscribe`:
//! `job.progress` and `job.state`, as an engine sends them.

use bw_core::api::Request;
use serde_json::{Value, json};

/// A `job.progress` of one job: the share done, the size, and the rate.
pub fn progress(seq: u64, id: &str, completed: u64, total: Option<u64>, rate: u64) -> Request {
    notification(
        "job.progress",
        json!({
            "seq": seq,
            "jobs": [{
                "id": id,
                "completedBytes": completed,
                "totalBytes": total,
                "bytesPerSecond": rate,
                "connections": 2,
            }],
        }),
    )
}

/// A `job.state` of one job, carrying the job's view when one is given.
pub fn state(seq: u64, id: &str, name: &str, previous: &str, current: &str, job: Option<Value>) -> Request {
    let mut params = json!({
        "seq": seq,
        "id": id,
        "name": name,
        "previous": previous,
        "current": current,
    });
    if let Some(job) = job {
        params["job"] = job;
    }
    notification("job.state", params)
}

/// A `job.state` that failed, carrying what the job recorded about it.
pub fn failed(
    seq: u64,
    id: &str,
    name: &str,
    kind: &str,
    message: Option<&str>,
    job: Option<Value>,
) -> Request {
    let mut params = json!({
        "seq": seq,
        "id": id,
        "name": name,
        "previous": "active",
        "current": "failed",
        "error": { "kind": kind, "message": message },
    });
    if let Some(job) = job {
        params["job"] = job;
    }
    notification("job.state", params)
}

fn notification(method: &str, params: Value) -> Request {
    Request {
        jsonrpc: "2.0".into(),
        id: None,
        method: method.into(),
        params,
    }
}
