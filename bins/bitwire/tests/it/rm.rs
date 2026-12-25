//! `rm` against a fake engine of the jobs in `support::changing`: what it
//! sends, what it asks, and what it refuses.

use crate::support::changing::{ACTIVE, COMPLETE, jobs};
use crate::support::library::Held;
use crate::support::schema::{violations_of_cli, violations_of_result};
use serde_json::{Value, json};

fn held() -> Held {
    Held::start(jobs(), 100)
}

#[tokio::test]
async fn a_finished_download_goes_off_the_list_and_its_file_stays() {
    let held = held();

    let ran = held.bitwire(&["rm", "01J2", "--yes"]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (0, "Removed 01J2K3M4 four.iso\n", "")
    );
    assert_eq!(
        held.seen.params_of("job.remove"),
        [json!({ "ids": [COMPLETE], "expect": "finished" })]
    );
}

#[tokio::test]
async fn trash_asks_the_engine_to_move_the_files() {
    let held = held();

    let ran = held.bitwire(&["rm", "01J2", "--trash", "--yes"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(
        held.seen.params_of("job.remove"),
        [json!({ "ids": [COMPLETE], "expect": "finished", "deleteData": true })]
    );
}

#[tokio::test]
async fn an_unfinished_download_needs_cancel_and_nothing_changes_without_it() {
    let held = held();

    let refused = held.bitwire(&["rm", "01J3", "01J2", "--yes"]).await;
    let cancelled = held.bitwire(&["rm", "01J3", "--cancel", "--yes"]).await;

    assert_eq!((refused.code, refused.out.as_str()), (2, ""));
    assert_eq!(
        refused.err,
        "error: 01J30000 isn't finished\nhint: add --cancel to remove it and delete its partial data.\n"
    );
    assert_eq!(
        (cancelled.code, cancelled.out.as_str()),
        (0, "Removed 01J30000 five.iso\n")
    );
    assert_eq!(
        held.seen.params_of("job.remove"),
        [json!({ "ids": [ACTIVE], "expect": "unfinished" })]
    );
}

#[tokio::test]
async fn finished_and_unfinished_downloads_go_in_two_calls_and_print_in_the_order_given() {
    let held = held();

    let ran = held
        .bitwire(&["rm", "01J3", "01J2", "--cancel", "--trash", "--yes"])
        .await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.out, "Removed 01J30000 five.iso\nRemoved 01J2K3M4 four.iso\n");
    assert_eq!(
        held.seen.params_of("job.remove"),
        [
            json!({ "ids": [COMPLETE], "expect": "finished", "deleteData": true }),
            json!({ "ids": [ACTIVE], "expect": "unfinished", "deleteData": true }),
        ]
    );
}

#[tokio::test]
async fn off_a_terminal_it_refuses_without_yes_before_asking_the_engine() {
    let held = held();

    let ran = held.bitwire(&["rm", "01J2"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(ran.err, "error: refusing to remove downloads without --yes\n");
    assert!(held.seen.params_of("job.list").is_empty(), "the engine was asked");
}

#[tokio::test]
async fn on_a_terminal_it_asks_and_removes_on_yes() {
    let held = held();

    let ran = held.bitwire_asked(&["rm", "01J2"], "y\n").await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Removed 01J2K3M4 four.iso\n"));
    assert_eq!(ran.err, "Remove 1 download: keep finished files? [y/N] ");
}

#[tokio::test]
async fn on_a_terminal_anything_but_yes_removes_nothing() {
    let held = held();

    for answer in ["n\n", "\n", "yep\n", ""] {
        let ran = held.bitwire_asked(&["rm", "01J2"], answer).await;

        assert_eq!((ran.code, ran.out.as_str()), (0, ""), "{answer:?}");
        assert_eq!(
            ran.err,
            "Remove 1 download: keep finished files? [y/N] Nothing removed.\n"
        );
    }
    assert!(held.seen.params_of("job.remove").is_empty());
}

#[tokio::test]
async fn the_question_says_what_happens_to_files_and_partial_data() {
    let held = held();

    let ran = held
        .bitwire_asked(&["rm", "01J3", "01J2", "--cancel", "--trash"], "n\n")
        .await;

    assert_eq!(
        ran.err,
        "Remove 2 downloads: move finished files to the Trash, delete the partial data of 1? [y/N] Nothing removed.\n"
    );
}

#[tokio::test]
async fn a_partial_failure_removes_the_rest_and_exits_1() {
    let held = held();

    let ran = held.bitwire(&["rm", "01J2", "01ZZ", "--yes"]).await;

    assert_eq!(ran.code, 1);
    assert_eq!(ran.out, "Removed 01J2K3M4 four.iso\n");
    assert_eq!(ran.err, "error: no download matches 01ZZ\nRemoved 1 of 2.\n");
}

#[tokio::test]
async fn json_prints_one_remove_result_for_both_calls() {
    let held = held();

    let ran = held
        .bitwire(&["rm", "01J3", "01J2", "--cancel", "--yes", "--json"])
        .await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(
        violations_of_result("job.remove", &document),
        Vec::<String>::new()
    );
    assert_eq!(violations_of_cli("rm", &document), Vec::<String>::new());
    assert_eq!(document["removedCount"], 2);
    assert_eq!(document["ids"], json!([COMPLETE, ACTIVE]));
}
