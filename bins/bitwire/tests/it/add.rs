use std::sync::Arc;

use bw_core::api::Request;
use bw_core::job::State;
use serde_json::{Value, json};

use crate::support::adding::{DOWNLOADS, added_id};
use crate::support::changing::jobs;
use crate::support::changing::{FAILED, PAUSED, QUEUED};
use crate::support::library::{Held, Override, job, night_queue, sized};
use crate::support::schema::violations_of_result;

const LINK: &str = "https://example.com/big.iso";

fn held() -> Held {
    Held::start(jobs(), 100)
}

fn rows(held: &Held) -> Vec<Value> {
    held.seen
        .params_of("job.add")
        .into_iter()
        .map(|params| params["inputs"].clone())
        .collect()
}

fn key_of(row: &Value) -> String {
    row["key"].as_str().expect("a key").to_owned()
}

fn is_key(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[tokio::test]
async fn a_link_is_added_with_its_own_key_and_printed() {
    let held = held();

    let ran = held.bitwire(&["add", LINK]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (0, format!("Added 01KAAAAA  big.iso → {DOWNLOADS}\n").as_str(), "")
    );
    assert_eq!(
        held.seen.params_of("job.add").len(),
        1,
        "one job.add on the happy path"
    );
    let sent = held.seen.params_of("job.add").remove(0);
    let key = key_of(&sent["inputs"][0]);
    assert!(is_key(&key), "{key}");
    assert_eq!(
        sent,
        json!({ "inputs": [{ "input": LINK, "key": key }], "options": {}, "onDuplicate": "skip" })
    );
}

#[tokio::test]
async fn each_row_and_each_run_has_a_key_of_its_own() {
    let held = held();
    let second = "https://example.com/b.iso";

    held.bitwire(&["add", LINK, second]).await;
    held.bitwire(&["add", LINK]).await;

    let calls = rows(&held);
    let keys = [key_of(&calls[0][0]), key_of(&calls[0][1]), key_of(&calls[1][0])];
    let distinct: std::collections::HashSet<&String> = keys.iter().collect();
    assert_eq!(distinct.len(), 3, "{keys:?}");
}

#[tokio::test]
async fn the_folder_queue_and_checksum_are_sent_and_the_queue_printed() {
    let held = held();
    let checksum = format!("sha256:{}", "ab".repeat(32));

    let ran = held
        .bitwire(&[
            "add",
            LINK,
            "--dir",
            "/tmp/iso",
            "--queue",
            "Night",
            "--checksum",
            &checksum,
        ])
        .await;

    assert_eq!(
        (ran.code, ran.out.as_str()),
        (0, "Added 01KAAAAA  big.iso → /tmp/iso  [night]\n"),
        "{}",
        ran.err
    );
    let sent = held.seen.params_of("job.add").remove(0);
    assert_eq!(
        sent["options"],
        json!({ "directory": "/tmp/iso", "queue": night_queue() })
    );
    assert_eq!(sent["inputs"][0]["checksum"], json!(checksum));
}

#[tokio::test]
async fn a_relative_folder_is_sent_from_where_the_command_runs() {
    let held = held();

    held.bitwire(&["add", LINK, "--dir", "iso"]).await;

    let folder = std::path::absolute("iso").expect("an absolute folder");
    assert_eq!(
        held.seen.params_of("job.add")[0]["options"]["directory"],
        json!(folder.to_str().expect("UTF-8"))
    );
}

#[tokio::test]
async fn a_folder_in_the_home_folder_is_printed_with_a_tilde_and_json_keeps_it_whole() {
    let held = held();
    let home = std::env::home_dir().expect("a home folder");
    let folder = home.join("iso");
    let folder = folder.to_str().expect("UTF-8");

    let ran = held.bitwire(&["add", LINK, "--dir", folder]).await;
    let json = held.bitwire(&["add", LINK, "--dir", folder, "--json"]).await;

    assert_eq!(ran.out, "Added 01KAAAAA  big.iso → ~/iso\n", "{}", ran.err);
    let document: Value = serde_json::from_str(&json.out).expect("JSON");
    assert_eq!(document["jobs"][0]["directory"], json!(folder));
}

#[tokio::test]
async fn a_known_size_is_printed() {
    let answer: Override = Arc::new(|request: &Request| {
        let view = sized(
            job(&added_id(0), "big.iso", State::Queued),
            0,
            Some(4_724_464_026),
        );
        let result = json!({ "jobs": [view], "addedCount": 1, "ids": [added_id(0)], "skippedCount": 0 });
        (request.method == "job.add").then_some(Ok(result))
    });
    let held = Held::answering(jobs(), 100, answer);

    let ran = held.bitwire(&["add", LINK]).await;

    assert_eq!(
        (ran.code, ran.out.as_str()),
        (0, "Added 01KAAAAA  big.iso  4.4 GiB\n"),
        "{}",
        ran.err
    );
}

#[tokio::test]
async fn a_duplicate_off_a_terminal_is_skipped_unless_on_duplicate_says_otherwise() {
    let held = held();
    let link = "https://example.com/four.iso";

    let skipped = held.bitwire(&["add", link]).await;
    let again = held.bitwire(&["add", link, "--on-duplicate", "add"]).await;
    held.bitwire(&["add", link, "--on-duplicate", "replace"]).await;

    assert_eq!(
        (skipped.code, skipped.out.as_str(), skipped.err.as_str()),
        (0, "Skipped four.iso (already 01J2K3M4)\n", "")
    );
    assert_eq!(again.out, format!("Added 01KAAAAA  four.iso → {DOWNLOADS}\n"));
    let calls = held.seen.params_of("job.add");
    let policies: Vec<&Value> = calls.iter().map(|params| &params["onDuplicate"]).collect();
    assert_eq!(policies, [&json!("skip"), &json!("add"), &json!("replace")]);
}

#[tokio::test]
async fn json_prints_the_job_add_result() {
    let held = held();

    let ran = held
        .bitwire(&["add", LINK, "https://example.com/four.iso", "--json"])
        .await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_result("job.add", &document), Vec::<String>::new());
    assert_eq!(
        (document["addedCount"].clone(), document["skippedCount"].clone()),
        (json!(1), json!(1))
    );
}

#[tokio::test]
async fn a_checksum_with_several_links_exits_2_before_the_engine_is_asked() {
    let held = held();
    let checksum = format!("sha256:{}", "ab".repeat(32));

    let ran = held
        .bitwire(&["add", LINK, "https://example.com/b.iso", "--checksum", &checksum])
        .await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        "error: --checksum is one file's, so it takes one link\n\
         hint: add each link with its own checksum in a command of its own.\n"
    );
    assert!(held.seen.params_of("job.add").is_empty());
}

#[tokio::test]
async fn a_link_no_protocol_takes_exits_2() {
    let held = held();

    let ran = held.bitwire(&["add", "ftp://example.com/big.iso"]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (2, "", "error: no protocol takes this link\n")
    );
}

#[tokio::test]
async fn a_file_not_on_this_computers_own_drives_exits_2_in_its_own_words() {
    let held = held();
    let share = r"\\nas\share\a.torrent";

    let ran = held.bitwire(&["add", share]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        format!(
            "error: {share}: Bitwire only opens files on this computer's own drives\n\
             hint: copy it to one of them, then add it.\n"
        )
    );
}

#[tokio::test]
async fn with_several_links_a_refused_one_fails_alone_and_the_others_are_added() {
    let held = held();
    let refused = "ftp://example.com/a.iso";

    let ran = held.bitwire(&["add", refused, LINK]).await;

    assert_eq!(ran.code, 1, "{}", ran.err);
    assert_eq!(ran.out, format!("Added 01KAAAAA  big.iso → {DOWNLOADS}\n"));
    assert_eq!(
        ran.err,
        format!("error: {refused}: no protocol takes this link\nAdded 1 of 2.\n")
    );
    let calls = rows(&held);
    assert_eq!(calls.len(), 2);
    assert_eq!(
        calls[1],
        json!([calls[0][1]]),
        "the link left is sent again with its key"
    );
}

#[tokio::test]
async fn a_reply_lost_to_a_dropped_connection_is_sent_again_with_the_same_keys_and_adds_once() {
    let held = Held::dropping_first(jobs(), "job.add");

    let ran = held.bitwire(&["add", LINK]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (0, format!("Added 01KAAAAA  big.iso → {DOWNLOADS}\n").as_str(), "")
    );
    let calls = rows(&held);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0], calls[1]);
}

#[tokio::test]
async fn a_key_source_that_fails_exits_1_before_anything_is_sent() {
    let held = held();

    let ran = held.bitwire_without_keys(&["add", LINK]).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, ""));
    assert_eq!(
        ran.err,
        "error: Bitwire can't make the add's keys: no random source\n"
    );
    assert!(held.seen.params_of("job.add").is_empty());
}

const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
const GATE: &str = "torrents are not available in this build";

#[tokio::test]
async fn torrents_the_gate_refuses_fail_alone_and_the_other_links_are_added() {
    let held = held();
    let file = "https://example.com/a.torrent";

    let ran = held.bitwire(&["add", MAGNET, LINK, file]).await;

    assert_eq!(ran.code, 1, "{}", ran.err);
    assert_eq!(ran.out, format!("Added 01KAAAAA  big.iso → {DOWNLOADS}\n"));
    assert_eq!(
        ran.err,
        format!("error: {MAGNET}: {GATE}\nerror: {file}: {GATE}\nAdded 1 of 3.\n")
    );
    let calls = rows(&held);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1], json!([calls[0][1]]));
}

#[tokio::test]
async fn a_torrent_alone_is_refused_with_its_reason_and_exit_2() {
    let held = held();

    let ran = held.bitwire(&["add", MAGNET]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (2, "", format!("error: {GATE}\n").as_str())
    );
}

#[tokio::test]
async fn the_summary_counts_what_was_added_and_what_was_already_in_downloads_apart() {
    let held = held();
    let refused = "ftp://example.com/a.iso";
    let (four, five) = ("https://example.com/four.iso", "https://example.com/five.iso");

    let one = held.bitwire(&["add", refused, four, LINK]).await;
    let two = held.bitwire(&["add", refused, four, five]).await;

    assert_eq!(
        one.err,
        format!("error: {refused}: no protocol takes this link\nAdded 1 of 3 (1 already in downloads).\n")
    );
    assert_eq!(
        two.err,
        format!("error: {refused}: no protocol takes this link\nAdded 0 of 3 (2 already in downloads).\n")
    );
    assert_eq!((one.code, two.code), (1, 1));
}

#[tokio::test]
async fn a_row_found_again_is_printed_where_its_link_was_given() {
    let answer: Override = Arc::new(|request: &Request| {
        let listed = |id: &str, name: &str| sized(job(id, name, State::Queued), 0, Some(10));
        let result = json!({
            "jobs": [listed(PAUSED, "two.iso")], "addedCount": 1, "ids": [PAUSED], "skippedCount": 0,
            "sameAdd": [{ "index": 0, "id": QUEUED }, { "index": 2, "id": FAILED }],
        });
        (request.method == "job.add").then_some(Ok(result))
    });
    let held = Held::answering(jobs(), 100, answer);
    let links = [
        "https://example.com/one.iso",
        "https://example.com/two.iso",
        "https://example.com/three.iso",
    ];

    let ran = held.bitwire(&["add", links[0], links[1], links[2]]).await;

    let names: Vec<&str> = ran
        .out
        .lines()
        .filter_map(|line| line.split_whitespace().nth(2))
        .collect();
    assert_eq!(names, ["one.iso", "two.iso", "three.iso"], "{}", ran.out);
}

#[tokio::test]
async fn a_repeat_of_an_earlier_link_gets_its_own_line_by_that_link() {
    let answer: Override = Arc::new(|request: &Request| {
        let listed = |id: &str, name: &str| sized(job(id, name, State::Queued), 0, Some(10));
        let result = json!({
            "jobs": [listed(QUEUED, "one.iso"), listed(PAUSED, "two.iso")],
            "addedCount": 2, "ids": [QUEUED, PAUSED], "skippedCount": 0,
            "repeats": [{ "index": 2, "of": 0 }],
        });
        (request.method == "job.add").then_some(Ok(result))
    });
    let held = Held::answering(jobs(), 100, answer);
    let links = [
        "https://example.com/one.iso",
        "https://example.com/two.iso",
        "https://example.com/one.iso",
    ];

    let ran = held.bitwire(&["add", links[0], links[1], links[2]]).await;

    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(lines.len(), 3, "{}", ran.out);
    assert!(lines[0].starts_with(&format!("Added {QUEUED}")), "{}", ran.out);
    assert!(lines[1].starts_with(&format!("Added {PAUSED}")), "{}", ran.out);
    assert_eq!(
        lines[2],
        format!("Skipped one.iso (already {QUEUED})"),
        "{}",
        ran.out
    );
}

#[tokio::test]
async fn a_folder_in_a_windows_home_folder_is_printed_with_a_tilde() {
    let answer: Override = Arc::new(|request: &Request| {
        let mut view = job(&added_id(0), "big.iso", State::Queued);
        view.directory = Some(r"C:\Users\Ana\iso".to_owned());
        let result = json!({ "jobs": [view], "addedCount": 1, "ids": [added_id(0)], "skippedCount": 0 });
        (request.method == "job.add").then_some(Ok(result))
    });
    let held = Held::answering(jobs(), 100, answer);
    let home = bitwire::Home::at(r"C:\Users\Ana", bw_core::own_path::Style::Windows);

    let ran = held.bitwire_with_home(&["add", LINK], home).await;

    assert_eq!(
        (ran.code, ran.out.as_str()),
        (0, "Added 01KAAAAA  big.iso → ~\\iso\n"),
        "{}",
        ran.err
    );
}
