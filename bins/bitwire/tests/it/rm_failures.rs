//! `rm` when some of it fails: references that match nothing, a second
//! call the engine refuses, data the disk keeps, and jobs the engine
//! skips; and who it asks.

use std::sync::Arc;

use bitwire::Terminals;
use bw_core::api::{ErrorKind, Request, RpcError};
use serde_json::{Value, json};

use crate::support::changes;
use crate::support::changing::{ACTIVE, COMPLETE, jobs};
use crate::support::library::Held;
use crate::support::schema::{violations_of_cli, violations_of_result};

fn held() -> Held {
    Held::start(jobs(), 100)
}

/// A fake whose `job.remove` of `group` answers `answer` instead.
fn removing(group: &'static str, answer: fn(&Value) -> Result<Value, RpcError>) -> Held {
    let first = Arc::new(move |request: &Request| {
        let is_group = request.params["expect"] == group;
        (request.method == "job.remove" && is_group).then(|| answer(&request.params))
    });
    Held::answering(jobs(), 100, first)
}

#[tokio::test]
async fn it_asks_only_when_stdin_and_stderr_are_terminals() {
    let held = held();
    let both = Terminals {
        is_stdin: true,
        is_stderr: true,
    };

    let asked = held.bitwire_at(&["rm", "01J2"], both, "y\n").await;

    assert_eq!(
        (asked.code, asked.out.as_str()),
        (0, "Removed 01J2K3M4 four.iso\n")
    );
    assert_eq!(asked.err, "Remove 1 download: keep finished files? [y/N] ");
    for (is_stdin, is_stderr) in [(true, false), (false, true), (false, false)] {
        let terminals = Terminals { is_stdin, is_stderr };

        let ran = held.bitwire_at(&["rm", "01J2"], terminals, "y\n").await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{terminals:?}");
        assert_eq!(ran.err, "error: refusing to remove downloads without --yes\n");
    }
    assert_eq!(held.seen.params_of("job.remove").len(), 1);
}

#[tokio::test]
async fn short_y_removes_without_asking() {
    let held = held();

    let ran = held.bitwire(&["rm", "01J2", "-y"]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (0, "Removed 01J2K3M4 four.iso\n", "")
    );
}

#[tokio::test]
async fn references_that_match_nothing_are_told_before_the_question_and_a_no_exits_2() {
    let held = held();

    let ran = held.bitwire_asked(&["rm", "01J2", "01ZZ"], "n\n").await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        "error: no download matches 01ZZ\nRemove 1 download: keep finished files? [y/N] Nothing removed.\n"
    );
    assert!(held.seen.params_of("job.remove").is_empty());
}

#[tokio::test]
async fn a_yes_after_references_that_match_nothing_removes_the_rest_and_tells_each_failure_once() {
    let held = held();

    let ran = held.bitwire_asked(&["rm", "01J2", "01ZZ"], "y\n").await;

    assert_eq!((ran.code, ran.out.as_str()), (1, "Removed 01J2K3M4 four.iso\n"));
    assert_eq!(
        ran.err,
        "error: no download matches 01ZZ\nRemove 1 download: keep finished files? [y/N] Removed 1 of 2.\n"
    );
}

#[tokio::test]
async fn when_nothing_matches_it_asks_nothing() {
    let held = held();

    let one = held.bitwire_asked(&["rm", "01ZZ"], "y\n").await;
    let two = held.bitwire_asked(&["rm", "01ZZ", "01ZY"], "y\n").await;

    assert_eq!((one.code, one.out.as_str()), (2, ""));
    assert_eq!(one.err, "error: no download matches 01ZZ\n");
    assert_eq!((two.code, two.out.as_str()), (1, ""));
    assert_eq!(
        two.err,
        "error: no download matches 01ZZ\nerror: no download matches 01ZY\nRemoved 0 of 2.\n"
    );
    assert!(held.seen.params_of("job.remove").is_empty());
}

fn busy(_: &Value) -> Result<Value, RpcError> {
    Err(RpcError::new(ErrorKind::Busy, "the engine is busy"))
}

fn with_undo(params: &Value) -> Result<Value, RpcError> {
    let mut answer = changes::remove(params, &jobs());
    answer["undo"] = json!("u1");
    Ok(answer)
}

/// The first call removes the finished job with an undo; the second fails.
fn second_fails() -> Held {
    let first = Arc::new(|request: &Request| {
        if request.method != "job.remove" {
            return None;
        }
        Some(match request.params["expect"].as_str() {
            Some("finished") => with_undo(&request.params),
            _ => busy(&request.params),
        })
    });
    Held::answering(jobs(), 100, first)
}

#[tokio::test]
async fn a_second_call_that_fails_still_prints_what_the_first_removed() {
    let held = second_fails();

    let ran = held.bitwire(&["rm", "01J3", "01J2", "--cancel", "--yes"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, "Removed 01J2K3M4 four.iso\n"));
    assert_eq!(ran.err, "error: the engine is busy\n");
}

#[tokio::test]
async fn a_second_call_that_fails_prints_the_first_calls_result_with_its_undo() {
    let held = second_fails();

    let ran = held
        .bitwire(&["rm", "01J3", "01J2", "--cancel", "--yes", "--json"])
        .await;

    assert_eq!((ran.code, ran.err.as_str()), (1, "error: the engine is busy\n"));
    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_cli("rm", &document), Vec::<String>::new());
    assert_eq!(document["ids"], json!([COMPLETE]));
    assert_eq!(document["undo"], "u1");
}

fn data_kept(_: &Value) -> Result<Value, RpcError> {
    Ok(json!({
        "removedCount": 1, "ids": [COMPLETE], "trashedCount": 0, "skippedCount": 0,
        "dataKept": [{ "id": COMPLETE, "storage": "permission_denied" }], "dataKeptCount": 1,
    }))
}

#[tokio::test]
async fn a_job_whose_data_stays_is_told_and_counts_as_removed() {
    let held = removing("finished", data_kept);

    let ran = held
        .bitwire(&["rm", "01J2", "01J3", "--cancel", "--trash", "--yes"])
        .await;
    let json = held
        .bitwire(&["rm", "01J2", "01J3", "--cancel", "--trash", "--yes", "--json"])
        .await;

    assert_eq!((ran.code, ran.out.as_str()), (1, "Removed 01J30000 five.iso\n"));
    assert_eq!(
        ran.err,
        "error: 01J2K3M4 was removed, but its data stays where it was\nRemoved 2 of 2.\n"
    );
    let document: Value = serde_json::from_str(&json.out).expect("JSON");
    assert_eq!(violations_of_cli("rm", &document), Vec::<String>::new());
    assert_eq!(
        violations_of_result("job.remove", &document),
        Vec::<String>::new()
    );
    assert_eq!(document["dataKeptCount"], 1);
}

fn gone(_: &Value) -> Result<Value, RpcError> {
    Ok(json!({
        "removedCount": 0, "ids": [], "trashedCount": 0, "skippedCount": 1,
        "skipped": [{ "id": COMPLETE, "reason": "gone" }],
    }))
}

fn state_changed(_: &Value) -> Result<Value, RpcError> {
    Ok(json!({
        "removedCount": 0, "ids": [], "trashedCount": 0, "skippedCount": 1,
        "skipped": [{ "id": ACTIVE, "reason": "state_changed" }],
    }))
}

#[tokio::test]
async fn a_job_the_engine_no_longer_has_or_that_changed_state_is_told() {
    let gone = removing("finished", gone);
    let changed = removing("unfinished", state_changed);

    let gone = gone.bitwire(&["rm", "01J2", "--yes"]).await;
    let changed = changed.bitwire(&["rm", "01J3", "--cancel", "--yes"]).await;

    assert_eq!((gone.code, gone.out.as_str()), (1, ""));
    assert_eq!(gone.err, "error: 01J2K3M4 is gone\n");
    assert_eq!((changed.code, changed.out.as_str()), (1, ""));
    assert_eq!(changed.err, "error: 01J30000 changed state, so it stays\n");
}

#[tokio::test]
async fn an_unfinished_download_without_cancel_still_tells_each_reference_that_matched_nothing() {
    let held = held();

    let ran = held.bitwire(&["rm", "01J3", "01ZZ", "--yes"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        "error: no download matches 01ZZ\n\
         error: 01J30000 isn't finished\nhint: add --cancel to remove it and delete its partial data.\n"
    );
    assert!(held.seen.params_of("job.remove").is_empty());
}

#[tokio::test]
async fn a_reference_told_before_the_question_keeps_its_hint() {
    let held = held();

    let ran = held.bitwire_asked(&["rm", "01J2", "ILOU"], "n\n").await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        "error: 'ILOU' is not a download's id\n\
         hint: give 4 to 26 characters of its id, as 'bitwire ls' prints it.\n\
         Remove 1 download: keep finished files? [y/N] Nothing removed.\n"
    );
}
