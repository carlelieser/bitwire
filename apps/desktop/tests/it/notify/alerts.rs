use std::cell::Cell;

use bitwire_desktop::notify::alerts::job_alert;
use bitwire_desktop::notify::content::Kind;
use bw_core::api::Request;
use serde_json::json;

use super::job;

fn event(method: &str, previous: &str, state: &str) -> Request {
    let job = job("disk.iso", state);
    let mut params = json!({
        "seq": 1, "id": job.id, "name": job.name, "previous": previous, "current": state, "job": job,
    });
    if state == "failed" {
        params["error"] = json!({ "kind": "network" });
    }
    Request {
        jsonrpc: "2.0".to_owned(),
        id: None,
        method: method.to_owned(),
        params,
    }
}

fn alert(event: &Request, is_attended: bool) -> Option<(Kind, String)> {
    job_alert(event, || is_attended).map(|(kind, content)| (kind, content.title))
}

#[test]
fn a_job_that_finishes_while_nobody_looks_notifies() {
    assert_eq!(
        alert(&event("job.state", "active", "complete"), false),
        Some((Kind::Finished, "disk.iso finished".to_owned()))
    );
}

#[test]
fn a_job_that_fails_while_nobody_looks_notifies() {
    assert_eq!(
        alert(&event("job.state", "active", "failed"), false),
        Some((Kind::Failed, "disk.iso failed".to_owned()))
    );
}

#[test]
fn nothing_notifies_while_the_person_looks_at_the_window() {
    assert_eq!(alert(&event("job.state", "active", "complete"), true), None);
    assert_eq!(alert(&event("job.state", "active", "failed"), true), None);
}

#[test]
fn other_states_other_events_and_a_state_that_did_not_change_are_quiet() {
    let quiet = [
        event("job.state", "queued", "active"),
        event("job.state", "active", "paused"),
        event("job.state", "complete", "complete"),
        event("job.progress", "active", "complete"),
        Request {
            jsonrpc: "2.0".to_owned(),
            id: None,
            method: "job.state".to_owned(),
            params: json!({}),
        },
    ];
    for event in &quiet {
        assert_eq!(alert(event, false), None, "{event:?}");
    }
}

#[test]
fn whether_the_person_looks_is_asked_only_for_a_job_that_finished_or_failed() {
    let asked = Cell::new(0);
    let is_attended = || {
        asked.set(asked.get() + 1);
        false
    };
    for event in [
        event("job.progress", "active", "active"),
        event("job.state", "queued", "active"),
        event("job.state", "complete", "complete"),
    ] {
        assert_eq!(job_alert(&event, is_attended), None);
    }
    assert_eq!(asked.get(), 0);

    assert!(job_alert(&event("job.state", "active", "failed"), is_attended).is_some());
    assert_eq!(asked.get(), 1);
}

#[test]
fn a_change_is_alerted_from_its_own_current_not_from_the_latest_job() {
    let stale = |previous: &str, current: &str| {
        let mut event = event("job.state", previous, "failed");
        event.params["current"] = json!(current);
        event
    };

    assert_eq!(alert(&stale("queued", "starting"), false), None);
    assert_eq!(
        alert(&stale("starting", "failed"), false),
        Some((Kind::Failed, "disk.iso failed".to_owned()))
    );
}

#[test]
fn a_job_gone_by_the_time_the_change_is_told_is_still_alerted_by_its_name() {
    let gone = |state: &str| {
        let mut gone = event("job.state", "active", state);
        gone.params.as_object_mut().expect("object").remove("job");
        gone
    };

    assert_eq!(
        alert(&gone("complete"), false),
        Some((Kind::Finished, "disk.iso finished".to_owned()))
    );
    assert_eq!(
        alert(&gone("failed"), false),
        Some((Kind::Failed, "disk.iso failed".to_owned()))
    );
}

#[test]
fn a_failure_is_worded_from_the_error_the_change_carries_not_from_the_job() {
    let mut retried = event("job.state", "active", "failed");
    retried.params["error"] = json!({ "kind": "disk_full" });
    retried.params["job"]["state"] = json!("queued");
    retried.params["job"]["error"] = json!({ "kind": "network" });

    let (kind, content) = job_alert(&retried, || false).expect("an alert");

    assert_eq!(kind, Kind::Failed);
    assert_eq!(content.body, "Failed · disk full");
}
