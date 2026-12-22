//! Which links the jobs have, as the tray hears of them, so the clipboard
//! monitor leaves those out (FEATURES F-1.2).

use bitwire_desktop::tray::jobs::Jobs;
use bw_core::api::Request;
use serde_json::{Value, json};

const LINK: &str = "https://example.com/disk.iso";

fn job(id: &str, input: &str, state: &str) -> Value {
    json!({
        "id": id, "queue": "main", "name": "disk.iso", "input": input,
        "state": state, "completedBytes": 0, "createdAt": 1, "conflict": "rename",
        "category": "other", "isCategoryChosen": false,
    })
}

fn send(jobs: &mut Jobs, method: &str, params: Value) {
    let event = json!({ "jsonrpc": "2.0", "method": method, "params": params });
    jobs.apply(&serde_json::from_value::<Request>(event).expect("event"));
}

fn load(list: &[Value]) -> Jobs {
    let mut jobs = Jobs::default();
    jobs.load(
        list.iter()
            .map(|job| serde_json::from_value(job.clone()).expect("job"))
            .collect(),
    );
    jobs
}

#[test]
fn a_link_is_a_jobs_whatever_state_the_job_is_in() {
    let jobs = load(&[
        job("a", LINK, "failed"),
        job("b", "https://example.com/b.zip", "complete"),
    ]);

    assert!(jobs.has_input(LINK));
    assert!(jobs.has_input("https://example.com/b.zip"));
    assert!(!jobs.has_input("https://example.com/other.iso"));
}

#[test]
fn a_link_added_later_is_a_jobs_and_a_removed_jobs_link_is_not() {
    let mut jobs = Jobs::default();

    send(
        &mut jobs,
        "job.added",
        json!({ "seq": 1, "job": job("a", LINK, "queued") }),
    );
    assert!(jobs.has_input(LINK));
    send(&mut jobs, "job.removed", json!({ "seq": 2, "id": "a" }));

    assert!(!jobs.has_input(LINK));
}

#[test]
fn a_link_two_jobs_have_stays_a_jobs_until_both_are_gone() {
    let mut jobs = load(&[job("a", LINK, "complete"), job("b", LINK, "active")]);

    send(&mut jobs, "job.removed", json!({ "seq": 1, "id": "a" }));
    assert!(jobs.has_input(LINK));
    send(&mut jobs, "job.removed", json!({ "seq": 2, "id": "b" }));

    assert!(!jobs.has_input(LINK));
}

#[test]
fn a_reload_forgets_the_links_of_jobs_that_are_gone() {
    let mut jobs = load(&[job("a", LINK, "complete")]);

    jobs.load(Vec::new());

    assert!(!jobs.has_input(LINK));
}
