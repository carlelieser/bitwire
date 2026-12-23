mod support;

use bw_core::api::events::JobUpdatedEvent;
use bw_core::api::job::JobView;
use bw_core::job::State;
use serde_json::json;
use support::records::record;

#[test]
fn an_update_from_an_engine_without_has_moved_decodes_as_not_moved() {
    let job = JobView::new(&record(State::Queued), |_| true);
    let wire = json!({ "seq": 3, "job": job });

    let event: JobUpdatedEvent = serde_json::from_value(wire).expect("decodes");

    assert!(!event.has_moved);
    assert_eq!(event.job, job);
}

#[test]
fn an_update_that_moved_the_job_says_so_in_camel_case() {
    let job = JobView::new(&record(State::Queued), |_| true);
    let wire = json!({ "seq": 3, "job": job, "hasMoved": true });

    let event: JobUpdatedEvent = serde_json::from_value(wire).expect("decodes");

    assert!(event.has_moved);
}
