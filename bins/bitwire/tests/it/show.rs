use crate::support::library::{Held, job, night_queue, sized};
use crate::support::schema::violations_of_result;
use bw_core::api::commands::{ConnectionStatus, ConnectionView};
use bw_core::api::job::{
    ChecksumOriginView, ChecksumStatus, ChecksumView, JobLogView, JobView, LogEntryView,
};
use bw_core::api::request::{CookiesView, CredentialsScheme, CredentialsView, RequestView};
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

fn connection(status: ConnectionStatus, host: Option<&str>, bytes_per_second: u64) -> ConnectionView {
    ConnectionView {
        status,
        host: host.map(str::to_owned),
        remaining: [0, 10],
        bytes_per_second,
        is_racer: false,
        retries: 0,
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
    (shown.queue, shown.category) = (night_queue(), "other".to_owned());
    (shown.created_at, shown.completed_at) = (1_782_000_000, Some(1_709_251_199));
    shown.directory = Some("/home/me/iso".to_owned());
    shown.error = Some(bw_core::api::job::JobErrorView {
        kind: "network".to_owned(),
        message: Some("the connection was reset".to_owned()),
        detail: None,
        challenge: None,
        http_status: None,
    });
    shown.log = Some(long_log());
    shown.request = Some(RequestView {
        user_agent: Some("curl/8".to_owned()),
        referrer_origin: Some("https://example.com".to_owned()),
        credentials: Some(CredentialsView {
            scheme: CredentialsScheme::Password,
            allow_unencrypted: false,
        }),
        header_names: vec!["Authorization".to_owned(), "X-Token".to_owned()],
        cookies: Some(CookiesView {
            count: 1,
            names: vec!["session".to_owned()],
        }),
        ..RequestView::default()
    });
    shown.connections = Some(vec![
        connection(ConnectionStatus::Downloading, Some("cdn.example.net"), 1_048_576),
        connection(ConnectionStatus::Stalled, None, 0),
    ]);
    shown.checksums = vec![verified_sha256()];
    shown
}

fn long_log() -> JobLogView {
    let mut entries = vec![entry(1, LogEvent::Added)];
    entries.extend((2..25).map(|seq| entry(seq, LogEvent::Retried)));
    entries.push(entry(25, LogEvent::Offline));
    JobLogView {
        entries,
        has_earlier: false,
        skipped_count: None,
    }
}

fn verified_sha256() -> ChecksumView {
    ChecksumView {
        algorithm: "sha256".to_owned(),
        expected: "abcd".to_owned(),
        origin: ChecksumOriginView::User,
        status: ChecksumStatus::Verified,
        actual: None,
        verified_at: None,
        is_weak: false,
        range: None,
    }
}

/// A job whose log the engine cut at its start.
fn twin() -> JobView {
    let mut shown = sized(job(TWIN, "twin.iso", State::Queued), 0, None);
    shown.log = Some(JobLogView {
        entries: vec![entry(1, LogEvent::Added)],
        has_earlier: true,
        skipped_count: None,
    });
    shown
}

fn log_from(first: u64) -> Vec<String> {
    let line = |second: u64, words: &str| format!("  2026-07-01 10:00:{second:02}  {words}");
    let added = (first == 1).then(|| line(1, "info  added"));
    let retried = (first.max(2)..25).map(|second| line(second, "info  retried"));
    let offline = line(25, "warning  offline");
    added.into_iter().chain(retried).chain([offline]).collect()
}

fn held() -> Held {
    let others = [twin(), sized(job(OTHER, "other.iso", State::Queued), 0, None)];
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
    let expected: Vec<String> = ["  (earlier entries are not shown)".to_owned()]
        .into_iter()
        .chain(log_from(6))
        .collect();
    assert_eq!(log_lines, expected);
    let head: Vec<&str> = ran.out.lines().take_while(|line| *line != "Log").collect();
    assert_eq!(head.join("\n"), SECTIONS);
}

const SECTIONS: &str = "\
Overview
  ID         01HF8Q2K3M0000000000000001
  Name       big.iso
  State      failed
  Progress   21%  953.7 MiB of 4.4 GiB
  Queue      night
  Category   other
  Folder     /home/me/iso
  Added      2026-06-21 00:00:00
  Completed  2024-02-29 23:59:59
  Error      network: the connection was reset

Sources
  https://example.com/big.iso

Connections
  downloading  cdn.example.net  1.0 MiB/s
  stalled  -  0 B/s

Checksums
  sha256  verified  abcd

Request
  User agent  curl/8
  Referrer    https://example.com
  Headers     Authorization, X-Token (values hidden)
  Cookies     session (values hidden)
  Sign-in     password (hidden)
";

#[tokio::test]
async fn log_prints_every_entry() {
    let ran = held()
        .bitwire(&["show", "01HF8Q2K3M0000000000000001", "--log"])
        .await;

    let log_lines: Vec<&str> = ran
        .out
        .lines()
        .skip_while(|line| *line != "Log")
        .skip(1)
        .collect();
    assert_eq!(log_lines, log_from(1));
}

#[tokio::test]
async fn a_private_download_says_private_yes() {
    let mut shown = sized(job(OTHER, "other.iso", State::Queued), 0, None);
    shown.is_private = true;
    let held = Held::start(vec![shown], 100);

    let ran = held.bitwire(&["show", "01J2"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.out.contains("Private"), "{}", ran.out);
    assert!(ran.out.contains("yes"), "{}", ran.out);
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

    assert!(first.out.contains(&format!("ID         {ID}\n")), "{}", first.out);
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
async fn a_log_the_engine_cut_says_so_before_its_entries() {
    let ran = held().bitwire(&["show", TWIN]).await;

    let log_lines: Vec<&str> = ran
        .out
        .lines()
        .skip_while(|line| *line != "Log")
        .skip(1)
        .collect();
    assert_eq!(
        log_lines,
        [
            "  (earlier entries are not shown)",
            "  2026-07-01 10:00:01  info  added"
        ]
    );
}
