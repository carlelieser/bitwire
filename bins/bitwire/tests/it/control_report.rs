//! What `pause`, `resume`, `retry` and `mv` print when the engine skips a
//! job or the read after the change fails, and how `mv --before` takes its
//! reference.

use std::sync::Arc;

use bw_core::api::{ErrorKind, Request, RpcError};
use serde_json::{Value, json};

use crate::support::changing::{ACTIVE, FAILED, PAUSED, QUEUED, jobs};
use crate::support::library::{Held, Override};

/// A fake that answers `job.list` by ids, the read after a change, as
/// `listed` says.
fn listing(listed: fn(&Value) -> Result<Value, RpcError>) -> Held {
    let first: Override = Arc::new(move |request: &Request| {
        let is_by_ids = request.params.get("ids").is_some();
        (request.method == "job.list" && is_by_ids).then(|| listed(&request.params))
    });
    Held::answering(jobs(), 100, first)
}

fn unreadable(_: &Value) -> Result<Value, RpcError> {
    Err(RpcError::new(ErrorKind::Busy, "the engine is busy"))
}

/// The jobs named, each said to need its whole id.
fn in_full(params: &Value) -> Result<Value, RpcError> {
    let named = params["ids"].as_array().cloned().unwrap_or_default();
    let rows: Vec<Value> = jobs()
        .into_iter()
        .filter(|job| named.iter().any(|id| *id == job.id))
        .map(|job| {
            let mut row = serde_json::to_value(job).expect("a job");
            row["idPrefixLength"] = json!(26);
            row
        })
        .collect();
    Ok(json!({ "jobs": rows }))
}

#[tokio::test]
async fn a_change_still_prints_when_the_read_after_it_fails() {
    let held = listing(unreadable);

    let ran = held.bitwire(&["pause", "01J3", "01HG"]).await;

    assert_eq!(ran.code, 1);
    assert_eq!(ran.out, "Paused 01J30000 five.iso\n");
    assert_eq!(
        ran.err,
        "error: 01HG0A1B can't be paused while failed\nPaused 1 of 2.\n"
    );
}

#[tokio::test]
async fn a_change_that_went_through_exits_0_when_the_read_after_it_fails() {
    let held = listing(unreadable);

    let ran = held.bitwire(&["pause", "01J3"]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (0, "Paused 01J30000 five.iso\n", "")
    );
}

#[tokio::test]
async fn lines_and_errors_use_the_lengths_read_after_the_command() {
    let held = listing(in_full);

    let ran = held.bitwire(&["pause", "01J3", "01HG"]).await;

    assert_eq!(ran.out, format!("Paused {ACTIVE} five.iso\n"));
    assert_eq!(
        ran.err,
        format!("error: {FAILED} can't be paused while failed\nPaused 1 of 2.\n")
    );
}

#[tokio::test]
async fn resume_and_retry_say_what_could_not_be_done() {
    let held = Held::start(jobs(), 100);

    let resumed = held.bitwire(&["resume", "01J3"]).await;
    let retried = held.bitwire(&["retry", "01J3"]).await;

    assert_eq!((resumed.code, resumed.out.as_str()), (1, ""));
    assert_eq!(
        resumed.err,
        "error: 01J30000 can't be resumed while downloading\n"
    );
    assert_eq!((retried.code, retried.out.as_str()), (1, ""));
    assert_eq!(
        retried.err,
        "error: 01J30000 can't be retried while downloading\n"
    );
}

/// A fake whose `job.pause` skips every job for `reason`.
fn skipping(reason: &'static str) -> Held {
    let first: Override = Arc::new(move |request: &Request| {
        let skipped: Vec<Value> = request.params["ids"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|id| json!({ "id": id, "reason": reason }))
            .collect();
        let answer = json!({
            "jobs": [], "changedCount": 0, "ids": [],
            "skippedCount": skipped.len(), "skipped": skipped,
        });
        (request.method == "job.pause").then_some(Ok(answer))
    });
    Held::answering(jobs(), 100, first)
}

#[tokio::test]
async fn a_job_the_engine_no_longer_has_or_that_changed_state_is_told() {
    let gone = skipping("gone").bitwire(&["pause", "01J3"]).await;
    let changed = skipping("state_changed").bitwire(&["pause", "01J3"]).await;

    assert_eq!((gone.code, gone.out.as_str()), (1, ""));
    assert_eq!(gone.err, "error: 01J30000 is gone\n");
    assert_eq!((changed.code, changed.out.as_str()), (1, ""));
    assert_eq!(changed.err, "error: 01J30000 changed state, so it stays\n");
}

#[tokio::test]
async fn mv_before_a_reference_that_fails_exits_2_and_moves_nothing() {
    let held = Held::start(jobs(), 100);

    let bad = held.bitwire(&["mv", "01J3", "--before", "ILOU"]).await;
    let several = held.bitwire(&["mv", "01J3", "--before", "01HF"]).await;
    let none = held.bitwire(&["mv", "01J3", "--before", "01ZZ"]).await;

    assert_eq!((bad.code, bad.out.as_str()), (2, ""));
    assert_eq!(
        bad.err,
        "error: 'ILOU' is not a download's id\nhint: give 4 to 26 characters of its id, as 'bitwire ls' prints it.\n"
    );
    assert_eq!((several.code, several.out.as_str()), (2, ""));
    assert_eq!(
        several.err,
        format!(
            "error: 01HF matches more than one download:\n  {QUEUED}  one.iso\n  {PAUSED}  two.iso\n\
             hint: use more characters of the id.\n"
        )
    );
    assert_eq!((none.code, none.out.as_str()), (2, ""));
    assert_eq!(none.err, "error: no download matches 01ZZ\n");
    assert!(held.seen.params_of("job.move").is_empty());
}
