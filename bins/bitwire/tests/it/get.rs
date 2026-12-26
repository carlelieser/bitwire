//! `get` adds a download and follows it until it is done: one line of
//! progress, the saved verdict, and the job's own status as the exit.

use std::sync::Arc;
use std::time::Duration;

use bw_core::api::job::{ChecksumOriginView, ChecksumStatus, ChecksumView, JobView};
use bw_core::api::{ErrorKind, Request, RpcError};
use bw_core::job::{Failure, JobErrorKind, State};
use serde_json::{Value, json};

use crate::support::adding::DOWNLOADS;
use crate::support::changing::COMPLETE;
use crate::support::events;
use crate::support::library::{Held, Override, job, sized};
use crate::support::schema::violations_of_result;

const LINK: &str = "https://example.com/big.iso";
/// The id the fake gives the first download it adds.
const ID: &str = "01KAAAAAAAAAAAAAAAAAAAA000";
const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;

/// The download as a finished job: its folder, its time, and a checksum
/// that matched.
fn done() -> JobView {
    let mut view = sized(job(ID, "big.iso", State::Complete), 4 * GIB, Some(4 * GIB));
    view.directory = Some(DOWNLOADS.to_owned());
    view.elapsed_seconds = 192;
    view.checksums.push(ChecksumView {
        algorithm: "sha256".to_owned(),
        expected: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".to_owned(),
        origin: ChecksumOriginView::User,
        status: ChecksumStatus::Verified,
        actual: None,
        verified_at: None,
        is_weak: false,
        range: None,
    });
    view
}

fn failed(kind: JobErrorKind) -> JobView {
    let state = State::Failed(Failure {
        kind,
        failed_step: None,
    });
    sized(job(ID, "big.iso", state), 2 * GIB, Some(4 * GIB))
}

fn view_json(view: &JobView) -> Value {
    serde_json::to_value(view).expect("a job")
}

fn terminal() -> bitwire::Terminal {
    bitwire::Terminal {
        width: Some(80),
        has_no_color: false,
    }
}

/// The progress and the done state of a download that finishes.
fn finishes() -> Vec<Request> {
    vec![
        events::progress(1, ID, 2 * GIB, Some(4 * GIB), 24 * MIB),
        events::state(2, ID, "big.iso", "active", "complete", Some(view_json(&done()))),
    ]
}

/// An engine from before events: `events.subscribe` is not found, and each
/// `job.get` answers the next view in order.
fn polled(views: Vec<Value>) -> Override {
    let remaining = std::sync::Mutex::new(views);
    Arc::new(move |request: &Request| match request.method.as_str() {
        "events.subscribe" => {
            let refused = RpcError::new(ErrorKind::MethodNotFound, "the engine has no events");
            Some(Err(refused))
        }
        "job.get" => Some(Ok(remaining.lock().expect("views").remove(0))),
        _ => None,
    })
}

#[tokio::test(start_paused = true)]
async fn a_download_is_followed_to_its_saved_verdict() {
    let held = Held::pushing(Vec::new(), 100, finishes(), Arc::new(|_| None));

    let ran = held.bitwire(&["get", LINK]).await;

    assert_eq!(ran.code, 0);
    assert_eq!(
        ran.out,
        "Saved /srv/downloads/big.iso (4.0 GiB in 3m 12s, sha256 verified)\n"
    );
    assert_eq!(ran.err, "");
    assert_eq!(
        held.seen.params_of("events.subscribe"),
        [json!({ "kinds": ["job.progress", "job.state"] })]
    );
    assert_eq!(held.seen.params_of("job.get"), [json!({ "id": ID })]);
    assert_eq!(
        held.seen.params_of("events.unsubscribe"),
        [json!({ "subscription": 1 })]
    );
}

#[tokio::test(start_paused = true)]
async fn the_add_carries_an_add_key_and_skips_a_duplicate() {
    let held = Held::pushing(Vec::new(), 100, finishes(), Arc::new(|_| None));

    held.bitwire(&["get", LINK]).await;

    let added = held.seen.params_of("job.add");
    assert_eq!(added.len(), 1);
    assert_eq!(added[0]["onDuplicate"], "skip");
    assert_eq!(added[0]["inputs"][0]["input"], LINK);
    let key = added[0]["inputs"][0]["key"].as_str().expect("an add key");
    assert_eq!(key.len(), 32, "128 random bits as 32 hex digits");
    assert!(key.chars().all(|c| c.is_ascii_hexdigit()));
}

#[tokio::test(start_paused = true)]
async fn on_a_terminal_the_line_is_drawn_in_place_and_cleared_for_the_verdict() {
    let held = Held::pushing(Vec::new(), 100, finishes(), Arc::new(|_| None));

    let ran = held.bitwire_on(&["get", LINK], terminal()).await;

    assert_eq!(ran.code, 0);
    assert_eq!(
        ran.err,
        "\rbig.iso  0 B\x1b[K\
         \rbig.iso  50% ██████▌░░░░░░  2.0/4.0 GiB  24.0 MiB/s  ETA 2m\x1b[K\
         \r\x1b[K"
    );
    assert!(ran.out.starts_with("Saved "), "{}", ran.out);
}

#[tokio::test(start_paused = true)]
async fn json_streams_the_events_of_this_job_and_ends_with_its_view() {
    let script = vec![
        events::progress(1, ID, 2 * GIB, Some(4 * GIB), 24 * MIB),
        events::progress(1, COMPLETE, 999, Some(999), 0),
        events::state(2, ID, "big.iso", "active", "complete", Some(view_json(&done()))),
    ];
    let held = Held::pushing(Vec::new(), 100, script, Arc::new(|_| None));

    let ran = held.bitwire(&["get", LINK, "--json"]).await;

    let lines: Vec<Value> = ran
        .out
        .lines()
        .map(|line| serde_json::from_str(line).expect("an NDJSON line"))
        .collect();
    assert_eq!(lines.len(), 3, "the other job's progress is left out");
    assert_eq!(lines[0]["seq"], 1);
    assert_eq!(lines[0]["jobs"][0]["id"], ID);
    assert_eq!(lines[0]["jobs"][0]["completedBytes"], 2 * GIB);
    assert_eq!(lines[1]["current"], "complete");
    assert_eq!(violations_of_result("job.get", &lines[2]), Vec::<String>::new());
    assert_eq!(lines[2]["state"], "complete");
    assert_eq!(ran.code, 0);
}

#[tokio::test(start_paused = true)]
async fn a_checksum_mismatch_exits_4() {
    let script = vec![events::failed(
        1,
        ID,
        "big.iso",
        "checksum_mismatch",
        Some("the file's digest is not the one it should be"),
        Some(view_json(&failed(JobErrorKind::ChecksumMismatch))),
    )];
    let held = Held::pushing(Vec::new(), 100, script, Arc::new(|_| None));

    let ran = held.bitwire(&["get", LINK]).await;

    assert_eq!(ran.code, 4);
    assert_eq!(ran.out, "");
    assert_eq!(ran.err, "error: the file's digest is not the one it should be\n");
}

#[tokio::test(start_paused = true)]
async fn a_failed_download_exits_1_with_its_own_error() {
    let script = vec![events::failed(
        1,
        ID,
        "big.iso",
        "network",
        Some("the server refused the connection"),
        Some(view_json(&failed(JobErrorKind::Network))),
    )];
    let held = Held::pushing(Vec::new(), 100, script, Arc::new(|_| None));

    let ran = held.bitwire(&["get", LINK]).await;

    assert_eq!(ran.code, 1);
    assert_eq!(ran.err, "error: the server refused the connection\n");
}

#[tokio::test(start_paused = true)]
async fn a_failure_the_engine_gave_no_message_for_is_named_by_its_kind() {
    // No job view in the event, so the job is read again to end the watch.
    let held = Held::pushing(
        Vec::new(),
        100,
        vec![events::failed(1, ID, "big.iso", "network", None, None)],
        Arc::new(|_| None),
    );

    let ran = held.bitwire(&["get", LINK]).await;

    assert_eq!(ran.code, 1);
    assert_eq!(ran.err, "error: the download failed (network)\n");
    assert_eq!(held.seen.params_of("job.get").len(), 2, "read again to end");
}

#[tokio::test(start_paused = true)]
async fn an_engine_without_events_is_asked_for_the_view_every_5_s() {
    let added = view_json(&sized(job(ID, "big.iso", State::Queued), 0, None));
    let active = view_json(&sized(job(ID, "big.iso", State::Active), 2 * GIB, Some(4 * GIB)));
    let held = Held::answering(Vec::new(), 100, polled(vec![added, active, view_json(&done())]));
    let began = tokio::time::Instant::now();

    let ran = held.bitwire(&["get", LINK]).await;

    assert_eq!(began.elapsed(), Duration::from_secs(10), "two polls a tick apart");
    assert_eq!(ran.err, "big.iso  50% ██████▌░░░░░░  2.0/4.0 GiB\n");
    assert_eq!(ran.code, 0);
    assert!(ran.out.starts_with("Saved /srv/downloads/big.iso"), "{}", ran.out);
}

#[tokio::test(start_paused = true)]
async fn a_link_already_in_downloads_is_followed_as_it_is() {
    let mut existing = sized(job(COMPLETE, "big.iso", State::Complete), 4 * GIB, Some(4 * GIB));
    existing.directory = Some(DOWNLOADS.to_owned());
    existing.elapsed_seconds = 192;
    let held = Held::start(vec![existing], 100);

    let ran = held.bitwire(&["get", LINK]).await;

    assert_eq!(ran.code, 0);
    assert_eq!(ran.out, "Saved /srv/downloads/big.iso (4.0 GiB in 3m 12s)\n");
    assert_eq!(held.seen.params_of("job.get"), [json!({ "id": COMPLETE })]);
    assert!(held.seen.params_of("job.remove").is_empty());
}

#[tokio::test(start_paused = true)]
async fn output_names_the_file_and_folds_it_into_its_folder() {
    let held = Held::pushing(
        Vec::new(),
        100,
        vec![events::state(
            1,
            ID,
            "big.iso",
            "active",
            "complete",
            Some(view_json(&done())),
        )],
        Arc::new(|_| None),
    );

    let ran = held.bitwire(&["get", LINK, "-o", "/tmp/out/big.iso"]).await;

    let added = held.seen.params_of("job.add");
    assert_eq!(added[0]["inputs"][0]["name"], "big.iso");
    assert_eq!(added[0]["options"]["directory"], "/tmp/out");
    assert_eq!(
        ran.out,
        "Saved /tmp/out/big.iso (4.0 GiB in 3m 12s, sha256 verified)\n"
    );
}
