//! `add` with more links than one `job.add` takes: 10,000 rows or 16 MiB
//! a call, so the rest go in calls after it, each row with its own key,
//! and the lines and the result are those of every call.

use std::collections::HashSet;

use serde_json::Value;

use crate::support::changing::jobs;
use crate::support::library::Held;

/// The rows of each `job.add` call, in order.
fn calls(held: &Held) -> Vec<Vec<Value>> {
    let params = held.seen.params_of("job.add");
    let rows = |params: &Value| params["inputs"].as_array().cloned().expect("rows");
    params.iter().map(rows).collect()
}

fn keys(calls: &[Vec<Value>]) -> HashSet<String> {
    let rows = calls.iter().flatten();
    rows.map(|row| row["key"].as_str().expect("a key").to_owned())
        .collect()
}

/// A link of about 60 KB, whose job is named by its last part.
fn fat(n: usize) -> String {
    format!("https://example.com/{}/f{n:04}.iso", "x".repeat(60_000))
}

#[tokio::test]
async fn more_links_than_a_call_takes_go_in_calls_of_at_most_10000_rows() {
    let held = Held::start(jobs(), 1_000);
    let links: Vec<String> = (0..10_001)
        .map(|n| format!("https://example.com/f{n:05}.iso"))
        .collect();
    let args: Vec<&str> = ["add"]
        .into_iter()
        .chain(links.iter().map(String::as_str))
        .collect();

    let ran = held.bitwire(&args).await;

    let sent = calls(&held);
    assert_eq!(sent.iter().map(Vec::len).collect::<Vec<_>>(), [10_000, 1]);
    assert_eq!(keys(&sent).len(), 10_001, "a key of its own for each row");
    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let names: Vec<&str> = ran
        .out
        .lines()
        .filter_map(|line| line.split_whitespace().nth(2))
        .collect();
    assert_eq!(names.len(), 10_001);
    assert_eq!((names[0], names[10_000]), ("f00000.iso", "f10000.iso"));
}

#[tokio::test]
async fn links_that_pass_one_message_go_in_calls_that_each_fit_one_and_json_combines_them() {
    let held = Held::start(jobs(), 1_000);
    let links: Vec<String> = (0..300).map(fat).collect();
    let args: Vec<&str> = ["add", "--json"]
        .into_iter()
        .chain(links.iter().map(String::as_str))
        .collect();

    let ran = held.bitwire(&args).await;

    let sent = calls(&held);
    assert!(sent.len() >= 2, "{} calls", sent.len());
    let sizes: Vec<usize> = held
        .seen
        .params_of("job.add")
        .iter()
        .map(|params| params.to_string().len())
        .collect();
    assert!(sizes.iter().all(|size| *size < 16 * 1024 * 1024), "{sizes:?}");
    assert_eq!(sent.iter().map(Vec::len).sum::<usize>(), 300);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(document["addedCount"], 300);
    assert_eq!(document["ids"].as_array().map(Vec::len), Some(300));
}
