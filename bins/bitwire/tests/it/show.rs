//! `bitwire show` against a fake engine of fixed jobs.

use crate::support::library::{Held, job, night_queue, sized};
use crate::support::schema::violations_of_result;
use bw_core::api::job::{JobLogView, JobView, LogEntryView};
use bw_core::api::request::{CookiesView, RequestView};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::log::LogEvent;
use serde_json::Value;

const ID: &str = "01HF8Q2K3M0000000000000001";
const TWIN: &str = "01HF8Q2K3M0000000000000002";
const OTHER: &str = "01J2K3M4N50000000000000005";

fn entry(seq: u64, event: LogEvent) -> LogEntryView {
    let level = event.level();
    LogEntryView {
        seq,
        at: 1_782_900_000 + i64::try_from(seq).expect("small"),
        level,
        event,
    }
}

/// A failed job in the night queue with a 25-entry log, a request, and
/// one connection.
fn failed_job() -> JobView {
    let failure = Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    };
    let mut shown = sized(
        job(ID, "big.iso", State::Failed(failure)),
        1_000_000_000,
        Some(4_724_464_026),
    );
    shown.queue = night_queue();
    shown.category = "other".to_owned();
    shown.directory = Some("/home/me/iso".to_owned());
    shown.error = Some(bw_core::api::job::JobErrorView {
        kind: "network".to_owned(),
        message: Some("the connection was reset".to_owned()),
        detail: None,
        challenge: None,
    });
    let mut entries = vec![entry(1, LogEvent::Added)];
    entries.extend((2..25).map(|seq| entry(seq, LogEvent::Retried)));
    entries.push(entry(25, LogEvent::Offline));
    shown.log = Some(JobLogView {
        entries,
        has_earlier: false,
    });
    shown.request = Some(RequestView {
        user_agent: Some("curl/8".to_owned()),
        header_names: vec!["Authorization".to_owned(), "X-Token".to_owned()],
        cookies: Some(CookiesView {
            count: 1,
            names: vec!["session".to_owned()],
        }),
        ..RequestView::default()
    });
    shown.connections = Some(Vec::new());
    shown
}

fn held() -> Held {
    let others = [
        sized(job(TWIN, "twin.iso", State::Queued), 0, None),
        sized(job(OTHER, "other.iso", State::Queued), 0, None),
    ];
    Held::start([vec![failed_job()], others.to_vec()].concat(), 100)
}

#[tokio::test]
async fn prints_the_sections_with_the_last_20_log_lines() {
    let ran = held().bitwire(&["show", "01HF8Q2K3M0000000000000001"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let log_lines: Vec<&str> = ran
        .out
        .lines()
        .skip_while(|line| *line != "Log")
        .skip(1)
        .collect();
    assert_eq!(log_lines.len(), 21, "the notice and 20 entries: {}", ran.out);
    assert_eq!(log_lines[0], "  (earlier entries are not shown)");
    assert!(log_lines[20].ends_with("warning  offline"), "{}", log_lines[20]);
    let head: Vec<&str> = ran.out.lines().take_while(|line| *line != "Log").collect();
    assert_eq!(head.join("\n"), SECTIONS);
}

const SECTIONS: &str = "\
Overview
  ID        01HF8Q2K3M0000000000000001
  Name      big.iso
  State     failed
  Progress  21%  953.7 MiB of 4.4 GiB
  Queue     night
  Category  other
  Folder    /home/me/iso
  Added     1970-01-01 00:00:00
  Error     network: the connection was reset

Sources
  https://example.com/big.iso

Connections
  none

Checksums
  none

Request
  User agent  curl/8
  Headers     Authorization, X-Token (values hidden)
  Cookies     session (values hidden)
";

#[tokio::test]
async fn log_prints_every_entry() {
    let ran = held()
        .bitwire(&["show", "01HF8Q2K3M0000000000000001", "--log"])
        .await;

    let log_lines = ran.out.lines().skip_while(|line| *line != "Log").skip(1).count();
    assert_eq!(log_lines, 25);
    assert!(!ran.out.contains("earlier entries"), "{}", ran.out);
}

#[tokio::test]
async fn json_is_the_engines_answer() {
    let held = held();

    let ran = held.bitwire(&["show", "01J2", "--json"]).await;

    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_result("job.get", &document), Vec::<String>::new());
    assert_eq!(document["id"], OTHER);
    let asked = &held.seen.params_of("job.get")[0];
    assert_eq!(
        asked["include"],
        serde_json::json!(["connections", "request", "log"])
    );
}

#[tokio::test]
async fn two_jobs_that_share_their_first_characters_print_ids_that_name_each() {
    let held = held();

    let first = held.bitwire(&["show", ID]).await;
    let other = held.bitwire(&["show", OTHER]).await;

    assert!(first.out.contains(&format!("ID        {ID}\n")), "{}", first.out);
    assert!(other.out.contains("ID        01J2K3M4\n"), "{}", other.out);
    let printed = held.bitwire(&["show", "01J2K3M4"]).await;
    assert!(printed.out.contains("Name      other.iso"), "{}", printed.out);
    let twin = held.bitwire(&["show", TWIN]).await;
    assert!(twin.out.contains(&format!("ID        {TWIN}\n")), "{}", twin.out);
    assert!(twin.out.contains("Name      twin.iso"), "{}", twin.out);
}

#[tokio::test]
async fn the_ids_printed_ask_the_engine_once_for_their_lengths() {
    let held = held();

    held.bitwire(&["show", "01J2"]).await;

    let lists = held.seen.params_of("job.list");
    assert_eq!(lists.len(), 2);
    assert_eq!(lists[1]["fields"], "withPrefix");
    assert_eq!(lists[1]["ids"], serde_json::json!([OTHER]));
}

#[tokio::test]
async fn a_log_line_has_its_time_level_and_event() {
    let ran = held().bitwire(&["show", ID, "--log"]).await;

    let first = ran
        .out
        .lines()
        .skip_while(|line| *line != "Log")
        .nth(1)
        .expect("an entry");
    assert!(first.ends_with("info  added"), "{first}");
}
