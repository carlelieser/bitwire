use std::sync::Arc;

use bw_core::api::{ErrorKind, Request, RpcError};
use serde_json::{Value, json};

use crate::support::adding::DOWNLOADS;
use crate::support::changing::jobs;
use crate::support::library::{Held, Override};
use crate::support::schema::violations_of_result;

const FOUR: &str = "https://example.com/four.iso";
const FIVE: &str = "https://example.com/five.iso";
const FRESH: &str = "https://example.com/b.iso";
const SKIPPED: &str = "Skipped four.iso (already 01J2K3M4)\n";

fn is_at_terminal() -> bitwire::Terminals {
    bitwire::Terminals {
        is_stdin: true,
        is_stderr: true,
    }
}

fn held() -> Held {
    Held::start(jobs(), 100)
}

#[tokio::test]
async fn on_a_terminal_a_duplicate_asks_and_skip_is_taken() {
    let held = held();

    let ran = held.bitwire_at(&["add", FOUR], is_at_terminal(), "s\n").await;

    assert_eq!((ran.code, ran.out.as_str()), (0, SKIPPED));
    assert_eq!(
        ran.err,
        "1 of 1 link already in downloads. [s]kip / [a]dd again / [r]eplace "
    );
    assert_eq!(held.seen.params_of("job.add")[0]["onDuplicate"], json!("skip"));
    assert_eq!(
        held.seen.params_of("job.checkDuplicates")[0]["inputs"],
        json!([FOUR])
    );
}

#[tokio::test]
async fn add_again_adds_a_link_a_download_has() {
    let held = held();

    let ran = held.bitwire_at(&["add", FOUR], is_at_terminal(), "a\n").await;

    assert_eq!(
        (ran.code, ran.out.as_str()),
        (0, format!("Added 01KAAAAA  four.iso → {DOWNLOADS}\n").as_str()),
        "{}",
        ran.err
    );
    assert_eq!(held.seen.params_of("job.add")[0]["onDuplicate"], json!("add"));
}

#[tokio::test]
async fn replace_takes_a_link_a_download_has() {
    let held = held();

    held.bitwire_at(&["add", FOUR], is_at_terminal(), "r\n").await;

    assert_eq!(held.seen.params_of("job.add")[0]["onDuplicate"], json!("replace"));
}

#[tokio::test]
async fn any_other_answer_skips() {
    let held = held();

    let blank = held.bitwire_at(&["add", FOUR], is_at_terminal(), "\n").await;
    let typed = held.bitwire_at(&["add", FOUR], is_at_terminal(), "maybe\n").await;

    assert_eq!((blank.code, typed.code), (0, 0));
    assert_eq!(blank.out, SKIPPED);
    assert_eq!(typed.out, SKIPPED);
    let calls = held.seen.params_of("job.add");
    let policies: Vec<&Value> = calls.iter().map(|params| &params["onDuplicate"]).collect();
    assert_eq!(policies, [&json!("skip"), &json!("skip")]);
}

#[tokio::test]
async fn a_terminal_add_of_links_no_download_has_asks_nothing() {
    let held = held();

    let ran = held.bitwire_at(&["add", FRESH], is_at_terminal(), "").await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.err, "");
    assert_eq!(ran.out, format!("Added 01KAAAAA  b.iso → {DOWNLOADS}\n"));
    assert!(!held.seen.params_of("job.checkDuplicates").is_empty());
    assert_eq!(held.seen.params_of("job.add")[0]["onDuplicate"], json!("skip"));
}

#[tokio::test]
async fn on_duplicate_leaves_the_question_and_the_probe_alone() {
    let held = held();

    let ran = held
        .bitwire_at(&["add", FOUR, "--on-duplicate", "add"], is_at_terminal(), "")
        .await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.err, "");
    assert_eq!(held.seen.params_of("job.add")[0]["onDuplicate"], json!("add"));
    assert!(held.seen.params_of("job.checkDuplicates").is_empty());
}

#[tokio::test]
async fn a_probe_the_engine_refuses_leaves_skip_to_stand() {
    let refuse: Override = Arc::new(|request: &Request| {
        (request.method == "job.checkDuplicates")
            .then(|| Err(RpcError::new(ErrorKind::Internal, "the probe is refused")))
    });
    let held = Held::answering(jobs(), 100, refuse);

    let ran = held.bitwire_at(&["add", FOUR], is_at_terminal(), "").await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.out, SKIPPED);
    assert_eq!(ran.err, "");
    assert_eq!(held.seen.params_of("job.add")[0]["onDuplicate"], json!("skip"));
}

#[tokio::test]
async fn the_question_counts_the_links_a_download_has() {
    let held = held();

    let ran = held
        .bitwire_at(&["add", FOUR, FIVE, FRESH], is_at_terminal(), "a\n")
        .await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(
        ran.err,
        "2 of 3 links already in downloads. [s]kip / [a]dd again / [r]eplace "
    );
    assert_eq!(
        held.seen.params_of("job.checkDuplicates")[0]["inputs"],
        json!([FOUR, FIVE, FRESH])
    );
    assert_eq!(held.seen.params_of("job.add")[0]["onDuplicate"], json!("add"));
}

#[tokio::test]
async fn a_question_needs_both_terminals() {
    let held = held();
    let is_stderr_piped = bitwire::Terminals {
        is_stdin: true,
        is_stderr: false,
    };

    let ran = held.bitwire_at(&["add", FOUR], is_stderr_piped, "").await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.err, "");
    assert_eq!(ran.out, SKIPPED);
}

#[tokio::test]
async fn json_asks_too_and_prints_its_document() {
    let held = held();

    let ran = held
        .bitwire_at(&["add", FOUR, "--json"], is_at_terminal(), "s\n")
        .await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_result("job.add", &document), Vec::<String>::new());
    assert_eq!(
        ran.err,
        "1 of 1 link already in downloads. [s]kip / [a]dd again / [r]eplace "
    );
}
