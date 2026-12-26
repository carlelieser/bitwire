//! How the fake answers its reads: the queues, the job list cut as the
//! engine's listing rule cuts it, and one job by its id.

use bw_core::api::job::JobView;
use bw_core::api::listing::Listing;
use bw_core::api::{ErrorKind, RpcError};
use bw_core::id_prefix::distinguishing_length;
use serde_json::{Value, json};

use super::library::{default_queue, night_queue};

pub fn queues() -> Value {
    let queue = |id: String, name: &str, is_default: bool| json!({ "id": id, "name": name, "maxActive": 3, "isPaused": false, "isDefault": is_default });
    let mut night = queue(night_queue(), "night", false);
    night["downloadLimit"] = json!(1_048_576);
    json!({ "queues": [queue(default_queue(), "Default", true), night] })
}

/// A fixed `engine.status`, as the fake answers it.
pub fn engine_status() -> Value {
    json!({
        "version": "9.9.9",
        "runningJobs": 1,
        "queuedJobs": 2,
        "pausedJobs": 0,
        "hasHadJobs": true,
        "uptimeSeconds": 192,
        "clients": 2,
    })
}

pub fn get(params: &Value, jobs: &[JobView]) -> Result<Value, RpcError> {
    let id = params["id"].as_str().unwrap_or_default();
    let found = jobs.iter().find(|job| job.id == id);
    let found = found.ok_or_else(|| RpcError::new(ErrorKind::NotFound, "no such job"))?;
    Ok(serde_json::to_value(found).expect("a job"))
}

fn is_kept(job: &JobView, params: &Value) -> bool {
    let has = |key: &str, value: &str| {
        params
            .get(key)
            .and_then(Value::as_array)
            .is_none_or(|list| list.iter().any(|item| item == value))
    };
    let state = serde_json::to_value(job.state).expect("state");
    let is_prefixed = params["idPrefix"]
        .as_str()
        .is_none_or(|prefix| job.id.starts_with(&prefix.to_uppercase()));
    let is_queued = params["queue"].as_str().is_none_or(|queue| job.queue == queue);
    is_prefixed && is_queued && has("ids", &job.id) && has("states", state.as_str().unwrap_or_default())
}

/// Cut as the engine's listing rule cuts it.
pub fn list(params: &Value, jobs: &[JobView], page: usize) -> Value {
    let kept: Vec<&JobView> = jobs.iter().filter(|job| is_kept(job, params)).collect();
    let start: usize = params["cursor"]
        .as_str()
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let asked = params["limit"].as_u64().map_or(page, |limit| limit as usize);
    let end = (start + asked.min(page)).min(kept.len());
    let with_prefix = params["fields"] == "withPrefix";
    let rows = kept[start..end].iter().map(|job| {
        let mut row = serde_json::to_value(job).expect("a job");
        if with_prefix {
            row["idPrefixLength"] = json!(prefix_length(jobs, &job.id));
        }
        row
    });
    let rows = Listing::default().first(rows).expect("rows");
    let end = start + rows.len();
    let mut answer = json!({ "jobs": rows });
    if end < kept.len() {
        answer["nextCursor"] = json!(end.to_string());
    }
    if params.get("cursor").is_none() {
        answer["total"] = json!(kept.len());
    }
    answer
}

fn prefix_length(jobs: &[JobView], id: &str) -> usize {
    let at = jobs
        .binary_search_by(|job| job.id.as_str().cmp(id))
        .expect("a held job");
    let neighbour = |index: Option<usize>| index.and_then(|index| jobs.get(index)).map(|job| job.id.as_str());
    distinguishing_length(id, [neighbour(at.checked_sub(1)), neighbour(Some(at + 1))])
}
