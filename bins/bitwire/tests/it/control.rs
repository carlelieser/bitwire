//! `pause`, `resume`, `retry` and `mv` against a fake engine of the jobs in
//! `support::changing`. Each takes jobs the same way, so what they share
//! is checked on `pause` and `resume`, and the table test runs the three
//! failures of a reference on every command.

use crate::support::changing::{ACTIVE, COMPLETE, FAILED, PAUSED, QUEUED, jobs};
use crate::support::library::{Held, night_queue};
use crate::support::schema::violations_of_result;
use serde_json::{Value, json};

fn held() -> Held {
    Held::start(jobs(), 100)
}

#[tokio::test]
async fn each_command_changes_a_job_and_prints_one_line() {
    let held = held();

    let paused = held.bitwire(&["pause", "01J3"]).await;
    let resumed = held.bitwire(&["resume", "01HF8Q2K3M0000000000000002"]).await;
    let retried = held.bitwire(&["retry", "01HG"]).await;

    assert_eq!(
        (paused.code, paused.out.as_str(), paused.err.as_str()),
        (0, "Paused 01J30000 five.iso\n", "")
    );
    assert_eq!(
        (resumed.code, resumed.out.as_str(), resumed.err.as_str()),
        (0, "Resumed 01HF8Q2K3M0000000000000002 two.iso\n", "")
    );
    assert_eq!(
        (retried.code, retried.out.as_str(), retried.err.as_str()),
        (0, "Retried 01HG0A1B three.iso\n", "")
    );
    assert_eq!(held.seen.params_of("job.pause"), [json!({ "ids": [ACTIVE] })]);
    assert_eq!(held.seen.params_of("job.resume"), [json!({ "ids": [PAUSED] })]);
    assert_eq!(held.seen.params_of("job.retry"), [json!({ "ids": [FAILED] })]);
}

#[tokio::test]
async fn ids_that_share_a_long_prefix_print_in_full_and_each_names_its_job() {
    let held = held();

    let ran = held.bitwire(&["pause", QUEUED]).await;

    assert_eq!(ran.out, format!("Paused {QUEUED} one.iso\n"));
    let read = held.seen.params_of("job.list");
    assert_eq!(read.last().expect("a read")["fields"], "withPrefix");
    assert_eq!(read.last().expect("a read")["ids"], json!([QUEUED]));
}

#[tokio::test]
async fn one_input_that_cannot_change_fails_with_exit_1() {
    let held = held();

    let ran = held.bitwire(&["pause", "01HG"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, ""));
    assert_eq!(ran.err, "error: 01HG0A1B can't be paused while failed\n");
}

#[tokio::test]
async fn a_partial_failure_prints_the_failures_then_how_many_went_through_and_exits_1() {
    let held = held();

    let ran = held.bitwire(&["pause", "01J3", "01HG", "01ZZ"]).await;

    assert_eq!(ran.code, 1);
    assert_eq!(ran.out, "Paused 01J30000 five.iso\n");
    assert_eq!(
        ran.err,
        "error: no download matches 01ZZ\nerror: 01HG0A1B can't be paused while failed\nPaused 1 of 3.\n"
    );
}

#[tokio::test]
async fn a_job_named_twice_is_changed_once() {
    let held = held();

    let ran = held.bitwire(&["pause", "01J3", ACTIVE]).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Paused 01J30000 five.iso\n"));
    assert_eq!(held.seen.params_of("job.pause"), [json!({ "ids": [ACTIVE] })]);
}

#[tokio::test]
async fn json_prints_the_engines_answer_exactly() {
    let held = held();

    let ran = held.bitwire(&["pause", "01J3", "--json"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_result("job.pause", &document), Vec::<String>::new());
    assert_eq!(document["ids"], json!([ACTIVE]));
}

#[tokio::test]
async fn json_with_a_failed_input_still_prints_the_answer_and_exits_1() {
    let held = held();

    let ran = held.bitwire(&["pause", "01J3", "01ZZ", "--json"]).await;

    assert_eq!(ran.code, 1);
    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(document["ids"], json!([ACTIVE]));
    assert_eq!(ran.err, "error: no download matches 01ZZ\nPaused 1 of 2.\n");
}

#[tokio::test]
async fn quiet_keeps_the_errors_and_the_exit_status() {
    let held = held();

    let ran = held.bitwire(&["pause", "01J3", "01ZZ", "-q"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, ""));
    assert_eq!(ran.err, "error: no download matches 01ZZ\n");
}

#[tokio::test]
async fn a_reference_that_fails_is_told_the_same_on_every_command() {
    let held = held();
    for command in [
        &["pause"][..],
        &["resume"],
        &["retry"],
        &["rm", "--yes"],
        &["mv", "--first"],
    ] {
        let bad = [command, &["ILOU"]].concat();
        let several = [command, &["01HF"]].concat();
        let none = [command, &["01ZZ"]].concat();

        let (bad, several, none) = (
            held.bitwire(&bad).await,
            held.bitwire(&several).await,
            held.bitwire(&none).await,
        );

        assert_eq!((bad.code, bad.out.as_str()), (2, ""), "{command:?}");
        assert_eq!(
            bad.err,
            "error: 'ILOU' is not a download's id\nhint: give 4 to 26 characters of its id, as 'bitwire ls' prints it.\n"
        );
        assert_eq!((several.code, several.out.as_str()), (2, ""), "{command:?}");
        assert_eq!(
            several.err,
            format!(
                "error: 01HF matches more than one download:\n  {QUEUED}  one.iso\n  {PAUSED}  two.iso\n\
                 hint: use more characters of the id.\n"
            )
        );
        assert_eq!((none.code, none.out.as_str()), (2, ""), "{command:?}");
        assert_eq!(none.err, "error: no download matches 01ZZ\n");
    }
    for method in ["job.pause", "job.resume", "job.retry", "job.remove", "job.move"] {
        assert!(held.seen.params_of(method).is_empty(), "{method} was called");
    }
}

#[tokio::test]
async fn mv_sends_the_queue_and_the_place() {
    let held = held();

    let to_queue = held.bitwire(&["mv", "01J3", "--queue", "NIGHT"]).await;
    let first = held.bitwire(&["mv", "01J3", "--first"]).await;
    let last = held.bitwire(&["mv", "01J3", "--last"]).await;
    let before = held.bitwire(&["mv", "01J3", "--before", "01J2"]).await;

    for ran in [&to_queue, &first, &last, &before] {
        assert_eq!(
            (ran.code, ran.out.as_str(), ran.err.as_str()),
            (0, "Moved 01J30000 five.iso\n", "")
        );
    }
    assert_eq!(
        held.seen.params_of("job.move"),
        [
            json!({ "ids": [ACTIVE], "queue": night_queue() }),
            json!({ "ids": [ACTIVE], "to": "top" }),
            json!({ "ids": [ACTIVE], "to": "bottom" }),
            json!({ "ids": [ACTIVE], "before": COMPLETE }),
        ]
    );
}

#[tokio::test]
async fn mv_without_a_place_or_with_two_exits_2() {
    let held = held();

    let none = held.bitwire(&["mv", "01J3"]).await;
    let two = held.bitwire(&["mv", "01J3", "--first", "--last"]).await;
    let queue = held.bitwire(&["mv", "01J3", "--queue", "nowhere"]).await;

    assert_eq!((none.code, two.code, queue.code), (2, 2, 2));
    assert_eq!(
        queue.err,
        "error: no queue named nowhere\nhint: run 'bitwire queue ls' to list them.\n"
    );
    assert!(held.seen.params_of("job.move").is_empty());
}

#[tokio::test]
async fn each_failed_input_of_several_keeps_its_hint() {
    let held = held();

    let ran = held.bitwire(&["pause", "01J3", "ILOU"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, "Paused 01J30000 five.iso\n"));
    assert_eq!(
        ran.err,
        "error: 'ILOU' is not a download's id\n\
         hint: give 4 to 26 characters of its id, as 'bitwire ls' prints it.\n\
         Paused 1 of 2.\n"
    );
}
