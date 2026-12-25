//! `add` once the engine has taken the rows: a read after it that fails
//! leaves the command done, and a later call that fails leaves the
//! earlier calls' lines standing.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bw_core::api::{ErrorKind, Request, RpcError};

use crate::support::adding::DOWNLOADS;
use crate::support::changing::jobs;
use crate::support::library::{Held, Override};

const LINK: &str = "https://example.com/big.iso";
const NOTE: &str = "The downloads were added, but reading them back failed: the engine is busy\n";

/// Answers `method` with an error, and every other call as the fake does.
fn failing(method: &'static str) -> Override {
    Arc::new(move |request: &Request| {
        (request.method == method).then(|| Err(RpcError::new(ErrorKind::Internal, "the engine is busy")))
    })
}

#[tokio::test]
async fn a_queue_list_that_fails_after_the_add_leaves_the_command_done() {
    let held = Held::answering(jobs(), 100, failing("queue.list"));

    let ran = held.bitwire(&["add", LINK]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (
            0,
            format!("Added 01KAAAAA  big.iso → {DOWNLOADS}\n").as_str(),
            NOTE
        )
    );
}

#[tokio::test]
async fn a_job_list_that_fails_after_the_add_prints_the_views_it_has_with_full_ids() {
    let held = Held::answering(jobs(), 100, failing("job.list"));

    let ran = held.bitwire(&["add", LINK]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (
            0,
            format!("Added 01KAAAAAAAAAAAAAAAAAAAA000  big.iso → {DOWNLOADS}\n").as_str(),
            NOTE
        )
    );
}

#[tokio::test]
async fn a_lookup_of_a_resent_add_that_fails_still_prints_its_ids() {
    let held = Held::dropping_first_answering(jobs(), "job.add", failing("job.list"));

    let ran = held.bitwire(&["add", LINK]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (0, "Added 01KAAAAAAAAAAAAAAAAAAAA000\n", NOTE)
    );
}

/// A link of about 60 KB, whose job is named by its last part.
fn fat(n: usize) -> String {
    format!("https://example.com/{}/f{n:04}.iso", "x".repeat(60_000))
}

#[tokio::test]
async fn a_later_call_that_fails_keeps_the_lines_and_errors_of_the_calls_before() {
    let calls = Arc::new(AtomicUsize::new(0));
    // The first call is refused at its first row and sent again; the third
    // is the second batch.
    let third_fails: Override = Arc::new(move |request: &Request| {
        let is_third = request.method == "job.add" && calls.fetch_add(1, Ordering::SeqCst) == 2;
        is_third.then(|| Err(RpcError::new(ErrorKind::Internal, "the engine is busy")))
    });
    let held = Held::answering(jobs(), 100, third_fails);
    let refused = "ftp://example.com/a.iso";
    let links: Vec<String> = std::iter::once(refused.to_owned())
        .chain((1..300).map(fat))
        .collect();
    let args: Vec<&str> = ["add"]
        .into_iter()
        .chain(links.iter().map(String::as_str))
        .collect();

    let ran = held.bitwire(&args).await;

    let added = ran.out.lines().count();
    assert!((1..299).contains(&added), "{added} lines");
    assert_eq!(
        (ran.code, ran.err),
        (
            1,
            format!(
                "error: {refused}: no protocol takes this link\nerror: the engine is busy\nAdded {added} of 300.\n"
            )
        )
    );
}
