//! `job.list`'s cursors and `ids` in `api/sort-cases.json`, which the
//! preview's fake engine runs too: a well-formed cursor only sets where
//! the page starts, and a malformed one, or one of another order, is
//! refused with its field, as is a malformed list of ids.

mod support;

use bw_core::api::ErrorKind;
use serde_json::{Value, json};
use support::Peer;

const CASES: &str = include_str!("../../../api/sort-cases.json");

/// A peer whose engine holds the cases' cursor jobs, added in order, and
/// the jobs' names by id.
async fn listed(cases: &Value) -> (Peer, Vec<(Value, String)>) {
    let mut peer = Peer::ready().await;
    let names: Vec<String> = cases["cursorJobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| job["name"].as_str().expect("name").to_owned())
        .collect();
    let inputs: Vec<String> = names
        .iter()
        .map(|name| format!("https://example.com/cases/{name}"))
        .collect();
    let added = peer.ok("job.add", json!({ "inputs": inputs })).await;
    let ids = added["jobs"].as_array().expect("jobs").iter();
    let named = ids.map(|job| job["id"].clone()).zip(names).collect();
    (peer, named)
}

fn names(ids: &[Value], named: &[(Value, String)]) -> Vec<String> {
    let name = |id: &Value| {
        named
            .iter()
            .find(|(known, _)| known == id)
            .map(|(_, name)| name.clone())
    };
    ids.iter().map(|id| name(id).expect("a case's job")).collect()
}

/// Runs each case of `cases[list]`: `params` of it are sent, and the
/// answer lists `after` (or `found`) by name, or is refused with `refused`.
async fn check(list: &str, params: fn(&Value) -> Value) {
    let cases: Value = serde_json::from_str(CASES).expect("the file lists cases");
    let (mut peer, named) = listed(&cases).await;
    for case in cases[list].as_array().expect("cases") {
        let about = &case["about"];
        let mut sent = params(case);
        sent["fields"] = json!("ids");
        if let Some(sort) = case.get("sort") {
            sent["sort"] = sort.clone();
        }
        let response = peer.call("job.list", sent).await;
        if let Some(field) = case.get("refused") {
            let error = response.error.expect("a refusal");
            assert_eq!(error.kind(), Some(ErrorKind::InvalidParams), "{about}");
            assert_eq!(&error.data["field"], field, "{about}");
            continue;
        }
        let result = response
            .result
            .unwrap_or_else(|| panic!("{about}: {:?}", response.error));
        let ids = result["ids"].as_array().expect("ids");
        let expected = case
            .get("after")
            .or_else(|| case.get("found"))
            .expect("an outcome");
        assert_eq!(json!(names(ids, &named)), *expected, "{about}");
    }
}

#[tokio::test(start_paused = true)]
async fn each_shared_cursor_case_pages_or_is_refused_as_listed() {
    check("cursors", |case| json!({ "cursor": case["cursor"] })).await;
}

#[tokio::test(start_paused = true)]
async fn each_shared_ids_case_keeps_or_is_refused_as_listed() {
    check("ids", |case| json!({ "ids": case["ids"] })).await;
}
