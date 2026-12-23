//! A job view always carries its category (FEATURES F-3.3), so a client
//! never has to guess one.

mod support;

use bw_core::api::job::JobView;
use bw_core::job::State;
use serde_json::json;
use support::records::record;

#[test]
fn a_job_view_always_names_its_category_and_whether_it_was_chosen() {
    let wire = serde_json::to_value(JobView::new(&record(State::Queued), |_| true)).expect("serializes");

    assert_eq!(
        (&wire["category"], &wire["isCategoryChosen"]),
        (&json!("other"), &json!(false))
    );
}

#[test]
fn a_job_view_without_its_category_is_refused() {
    let mut wire = serde_json::to_value(JobView::new(&record(State::Queued), |_| true)).expect("serializes");
    let fields = wire.as_object_mut().expect("an object");

    for field in ["category", "isCategoryChosen"] {
        let mut without = fields.clone();
        without.remove(field);
        let read = serde_json::from_value::<JobView>(without.into());
        assert!(read.is_err(), "{field} is required");
    }
}
