//! What the fake engine answers the commands that change jobs, queues and
//! limits with: the jobs named change as the real engine's rules for their
//! state say, and nothing is kept, so a test reads what was sent from
//! `Seen`.

use bw_core::api::job::JobView;
use bw_core::api::{ErrorKind, RpcError};
use serde_json::{Value, json};

/// The states a command applies to; `None` is every state.
fn applies_to(method: &str) -> Option<&'static [&'static str]> {
    match method {
        "job.pause" => Some(&["queued", "waiting", "active", "starting"]),
        "job.resume" => Some(&["paused"]),
        "job.retry" => Some(&["failed"]),
        _ => None,
    }
}

fn state_of(job: &JobView) -> String {
    serde_json::to_value(job.state)
        .expect("state")
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn named<'a>(params: &Value, jobs: &'a [JobView]) -> Vec<(String, Option<&'a JobView>)> {
    let ids = params["ids"].as_array().cloned().unwrap_or_default();
    let ids = ids.iter().filter_map(Value::as_str);
    ids.map(|id| (id.to_owned(), jobs.iter().find(|job| job.id == id)))
        .collect()
}

fn skipped(id: &str, reason: &str) -> Value {
    json!({ "id": id, "reason": reason })
}

/// `job.pause`, `job.resume`, `job.retry` and `job.move`.
pub fn change(method: &str, params: &Value, jobs: &[JobView]) -> Value {
    let (mut changed, mut skips) = (Vec::new(), Vec::new());
    for (id, found) in named(params, jobs) {
        let allowed = applies_to(method)
            .is_none_or(|states| found.is_some_and(|job| states.contains(&state_of(job).as_str())));
        match found {
            Some(job) if allowed => changed.push(job.clone()),
            Some(_) => skips.push(skipped(&id, "not_allowed")),
            None => skips.push(skipped(&id, "gone")),
        }
    }
    json!({
        "jobs": changed,
        "changedCount": changed.len(),
        "ids": changed.iter().map(|job| job.id.clone()).collect::<Vec<_>>(),
        "skippedCount": skips.len(),
        "skipped": skips,
    })
}

/// `job.remove`: the jobs of the group `expect` names go, and the finished
/// ones among them go to the Trash when `deleteData` says so.
pub fn remove(params: &Value, jobs: &[JobView]) -> Value {
    let (mut removed, mut skips, mut trashed) = (Vec::new(), Vec::new(), 0);
    for (id, found) in named(params, jobs) {
        let Some(job) = found else {
            skips.push(skipped(&id, "gone"));
            continue;
        };
        let group = if state_of(job) == "complete" {
            "finished"
        } else {
            "unfinished"
        };
        if params["expect"].as_str().is_some_and(|expect| expect != group) {
            skips.push(skipped(&id, "state_changed"));
            continue;
        }
        trashed += usize::from(group == "finished" && params["deleteData"] == true);
        removed.push(id);
    }
    json!({
        "removedCount": removed.len(),
        "ids": removed,
        "trashedCount": trashed,
        "skippedCount": skips.len(),
        "skipped": skips,
    })
}

/// `engine.setLimits`, `queue.update` and `settings.get`.
pub fn other(method: &str, params: &Value) -> Result<Value, RpcError> {
    match method {
        "engine.setLimits" if params["download"].is_null() => Ok(json!({})),
        "engine.setLimits" => Ok(json!({ "download": params["download"] })),
        "queue.update" => Ok(json!({
            "id": params["id"], "name": "night", "maxActive": 3, "isPaused": false,
            "isDefault": false, "downloadLimit": params["downloadLimit"],
        })),
        "settings.get" => Ok(json!({ "limits.download": "5MB" })),
        other => Err(RpcError::new(
            ErrorKind::Internal,
            format!("the fake has no {other}"),
        )),
    }
}
