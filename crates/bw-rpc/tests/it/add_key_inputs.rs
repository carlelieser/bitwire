//! What tells a keyed `job.add` row sent again from another row under the
//! same key (ARCHITECTURE §9.2): secret values count by name or presence
//! only, header names case-folded as a sorted multiset, the key in either
//! case; any other change of the row is refused naming `key`.

use bw_core::ids::JobId;
use bw_core::ports::StatePort;
use serde_json::{Value, json};

use crate::support::keyed::{KEY, OTHER_KEY, answer, refusal, refused_key};
use crate::support::{Peer, URL};

/// A row of `URL` under `KEY` with `options` of its own and `name`.
fn row(options: Value, name: &str) -> Value {
    json!({ "inputs": [{ "input": URL, "key": KEY, "name": name, "options": options }] })
}

fn headers(pairs: &[(&str, &str)]) -> Value {
    let headers: Vec<Value> = pairs
        .iter()
        .map(|(name, value)| json!({ "name": name, "value": value }))
        .collect();
    json!({ "headers": headers })
}

/// Adds `first`, then sends `again`: whether it was answered as the
/// same add of the first's job, and the refusal's data if refused.
async fn sent_after(first: Value, again: Value) -> (bool, Option<Value>) {
    let mut peer = Peer::ready().await;
    let added = answer(&mut peer, first).await;
    let resent = peer.call("job.add", again).await;
    let same = json!([{ "index": 0, "id": added["ids"][0] }]);
    let is_same = resent.result.is_some_and(|result| result["sameAdd"] == same);
    (is_same, resent.error.map(|error| error.data))
}

#[tokio::test(start_paused = true)]
async fn only_a_secret_value_changed_is_the_same_add_and_the_job_keeps_its_own() {
    let mut peer = Peer::ready().await;
    let first = answer(&mut peer, row(json!({ "cookies": "session=abc" }), "a.bin")).await;
    let id: JobId = first["ids"][0]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("an id");
    let sealed = peer.state.request_context(id).await.expect("read");

    let again = answer(&mut peer, row(json!({ "cookies": "session=xyz" }), "a.bin")).await;

    assert_eq!(again["sameAdd"], json!([{ "index": 0, "id": first["ids"][0] }]));
    assert_eq!(peer.state.request_context(id).await.expect("read"), sealed);
}

#[tokio::test(start_paused = true)]
async fn a_header_value_or_password_changed_is_the_same_add() {
    let login = |password: &str| {
        let credentials = json!({ "scheme": "password", "userName": "me", "password": password });
        json!({ "headers": [{ "name": "X-Token", "value": password }], "credentials": credentials })
    };

    let answered = sent_after(row(login("one"), "a.bin"), row(login("two"), "a.bin")).await;

    assert_eq!(answered, (true, None));
}

#[tokio::test(start_paused = true)]
async fn a_cookie_added_or_removed_is_refused_naming_key() {
    let with = row(json!({ "cookies": "session=abc" }), "a.bin");
    let without = row(json!({}), "a.bin");

    let (_, added) = sent_after(without.clone(), with.clone()).await;
    let (_, removed) = sent_after(with, without).await;

    assert_eq!(added, refused_key(0));
    assert_eq!(removed, refused_key(0));
}

#[tokio::test(start_paused = true)]
async fn another_header_name_or_name_is_refused_naming_key() {
    let first = row(headers(&[("X-One", "1")]), "a.bin");

    let (_, header) = sent_after(first.clone(), row(headers(&[("X-Two", "1")]), "a.bin")).await;
    let (_, name) = sent_after(first, row(headers(&[("X-One", "1")]), "b.bin")).await;

    assert_eq!(header, refused_key(0));
    assert_eq!(name, refused_key(0));
}

#[tokio::test(start_paused = true)]
async fn header_names_in_another_order_or_case_are_the_same_add() {
    let first = row(headers(&[("X-One", "1"), ("X-Two", "2")]), "a.bin");
    let again = row(headers(&[("x-two", "2"), ("X-ONE", "1")]), "a.bin");

    let answered = sent_after(first, again).await;

    assert_eq!(answered, (true, None));
}

#[tokio::test(start_paused = true)]
async fn a_header_name_given_once_more_is_refused_naming_key() {
    let first = row(headers(&[("X-One", "1")]), "a.bin");
    let again = row(headers(&[("X-One", "1"), ("x-one", "2")]), "a.bin");

    let (_, refused) = sent_after(first, again).await;

    assert_eq!(refused, refused_key(0));
}

#[tokio::test(start_paused = true)]
async fn a_key_in_the_other_case_is_the_same_key_and_one_past_32_digits_is_refused() {
    let lower = json!({ "inputs": [{ "input": URL, "key": OTHER_KEY.to_ascii_lowercase() }] });
    let upper = json!({ "inputs": [{ "input": URL, "key": OTHER_KEY }] });
    let long = format!("{OTHER_KEY}0");
    let mut peer = Peer::ready().await;
    let first = answer(&mut peer, lower).await;

    let again = answer(&mut peer, upper).await;
    let too_long = refusal(&mut peer, json!({ "inputs": [{ "input": URL, "key": long }] })).await;

    assert_eq!(again["sameAdd"], json!([{ "index": 0, "id": first["ids"][0] }]));
    assert_eq!(too_long, refused_key(0));
}

#[tokio::test(start_paused = true)]
async fn a_name_preview_takes_a_rows_key_and_never_refuses_for_it() {
    let mut peer = Peer::ready().await;
    let rows = json!({ "inputs": [{ "input": URL, "key": KEY }, { "input": URL, "key": "not a key" }] });

    let preview = peer.call("job.previewNames", rows).await;

    assert!(preview.error.is_none(), "{:?}", preview.error);
}
