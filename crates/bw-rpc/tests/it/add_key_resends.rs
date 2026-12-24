//! A `job.add` that names one input on several keyed rows, sent again
//! (ARCHITECTURE §9.2): each row gets the answer it got the first time,
//! and `replace` never takes a job the same call added or answered as the
//! same add.

use crate::support::keyed::{KEY, OTHER_KEY, answer, job_count, keyed};
use crate::support::{Peer, URL};
use serde_json::{Value, json};

/// One input on two rows, under two keys, with `on_duplicate`.
fn one_input_twice(on_duplicate: &str) -> Value {
    let rows = [keyed(URL, KEY), keyed(URL, OTHER_KEY)];
    json!({ "inputs": rows, "onDuplicate": on_duplicate })
}

/// What an answer says of the rows past the first: the jobs it skipped
/// for them, and the rows it answered as the same add.
fn later_rows(answer: &Value) -> (Value, Value) {
    let same = answer.get("sameAdd").cloned().unwrap_or_else(|| json!([]));
    let later = same.as_array().map(|rows| {
        let rows = rows.iter().filter(|row| row["index"] != 0);
        rows.cloned().collect::<Vec<_>>()
    });
    (answer["skippedCount"].clone(), json!(later))
}

#[tokio::test(start_paused = true)]
async fn a_call_naming_one_input_twice_sent_again_adds_nothing() {
    let mut peer = Peer::ready().await;
    let first = answer(&mut peer, one_input_twice("error")).await;

    let again = answer(&mut peer, one_input_twice("error")).await;

    assert_eq!(again["addedCount"], 0);
    assert_eq!(again["sameAdd"], json!([{ "index": 0, "id": first["ids"][0] }]));
    assert_eq!(job_count(&mut peer).await, Some(1));
}

#[tokio::test(start_paused = true)]
async fn each_row_of_one_input_under_skip_gets_the_answer_it_got_before() {
    let mut peer = Peer::ready().await;
    let first = answer(&mut peer, one_input_twice("skip")).await;

    let again = answer(&mut peer, one_input_twice("skip")).await;

    assert_eq!(later_rows(&again), later_rows(&first));
    assert_eq!(again["sameAdd"][0]["id"], first["ids"][0]);
}

#[tokio::test(start_paused = true)]
async fn replace_sent_again_keeps_the_job_the_first_row_added() {
    let mut peer = Peer::ready().await;
    let first = answer(&mut peer, one_input_twice("replace")).await;

    let again = answer(&mut peer, one_input_twice("replace")).await;

    assert_eq!(again["addedCount"], 0);
    assert_eq!(again["sameAdd"], json!([{ "index": 0, "id": first["ids"][0] }]));
    let kept = peer.call("job.get", json!({ "id": first["ids"][0] })).await;
    assert!(kept.error.is_none(), "{:?}", kept.error);
}

#[tokio::test(start_paused = true)]
async fn replace_never_takes_the_job_a_row_of_the_call_is_answered_with() {
    let mut peer = Peer::ready().await;
    let first = answer(&mut peer, json!({ "inputs": [keyed(URL, KEY)] })).await;
    let id = &first["ids"][0];
    let rows = json!([{ "input": URL }, keyed(URL, KEY)]);

    let again = answer(&mut peer, json!({ "inputs": rows, "onDuplicate": "replace" })).await;

    assert_eq!(again["sameAdd"], json!([{ "index": 1, "id": id }]));
    assert_eq!(
        (&again["addedCount"], &again["skippedCount"]),
        (&json!(0), &json!(1))
    );
    assert_eq!(again["skipped"][0]["id"], *id);
    assert_eq!(job_count(&mut peer).await, Some(1));
}
