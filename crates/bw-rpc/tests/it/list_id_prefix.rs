use crate::support::Peer;
use bw_core::api::ErrorKind;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, JobSource, JobStatus, StatePort, StateWrite};
use serde_json::{Value, json};

const QUEUED: &str = "01BX5ZZKBKACTAV9WEVGEMMVR1";
const PAUSED: &str = "01BX5ZZKBKACTAV9WEVGEMMVR2";
const DONE: &str = "01BX5ZZKBKACTAV9WEVGEMMVRY";
const FAILED: &str = "01BX5ZZKBKACTAV9WEVGEMMVRZ";
const ASIDE: &str = "01D39ZY06FGSCTVN4T2V9PKHFZ";

fn ids(page: &Value) -> Vec<String> {
    let jobs = page["jobs"].as_array().expect("jobs");
    let id = |job: &Value| job["id"].as_str().expect("id").to_owned();
    jobs.iter().map(id).collect()
}

fn record(id: &str, name: &str, state: State, queue: QueueId) -> JobRecord {
    let input = Locator::parse(&format!("https://example.com/{name}")).expect("a URL");
    JobRecord {
        source: JobSource {
            name: name.to_owned(),
            ..JobRecord::queued(id.parse::<JobId>().expect("a job id"), queue, input.clone()).source
        },
        status: JobStatus {
            state: state,
            ..JobRecord::queued(id.parse::<JobId>().expect("a job id"), queue, input.clone()).status
        },
        ..JobRecord::queued(id.parse::<JobId>().expect("a job id"), queue, input)
    }
}

/// Fixed ids, so each prefix matches the jobs it is named for and no others.
async fn seeded() -> Peer {
    let peer = Peer::ready().await;
    let queue = peer.state.queues().await.expect("queues")[0].id;
    let failure = Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    };
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let records = [
        record(QUEUED, "queued", State::Queued, queue),
        record(PAUSED, "paused", paused, queue),
        record(DONE, "done", State::Complete, queue),
        record(FAILED, "failed", State::Failed(failure), queue),
        record(ASIDE, "aside", State::Queued, queue),
    ];
    let writes = records.into_iter().map(StateWrite::put_job).collect();
    peer.state.commit(writes).await.expect("seed");
    peer
}

async fn listed(peer: &mut Peer, params: Value) -> Vec<String> {
    ids(&peer.ok("job.list", params).await)
}

#[tokio::test(start_paused = true)]
async fn a_prefix_matches_its_jobs_across_active_and_history() {
    let mut peer = seeded().await;

    let page = peer.ok("job.list", json!({ "idPrefix": "01BX" })).await;

    assert_eq!(ids(&page), [QUEUED, PAUSED, DONE, FAILED]);
    assert_eq!(page["total"], json!(4));
    assert_eq!(listed(&mut peer, json!({ "idPrefix": QUEUED })).await, [QUEUED]);
    assert_eq!(
        listed(&mut peer, json!({ "idPrefix": &DONE[..25] })).await,
        [QUEUED, PAUSED, DONE, FAILED]
    );
}

#[tokio::test(start_paused = true)]
async fn a_prefix_in_lower_case_matches_as_in_upper_case() {
    let mut peer = seeded().await;

    for text in ["01d3", "01D3", "01d39z", "01D39Z"] {
        let found = listed(&mut peer, json!({ "idPrefix": text })).await;
        assert_eq!(found, [ASIDE], "prefix {text}");
    }
    let found = listed(&mut peer, json!({ "idPrefix": DONE.to_lowercase() })).await;
    assert_eq!(found, [DONE]);
}

#[tokio::test(start_paused = true)]
async fn a_prefix_beside_other_filters_keeps_the_jobs_that_match_both() {
    let mut peer = seeded().await;

    let params = json!({ "idPrefix": "01bx", "states": ["failed", "complete"], "query": "done" });

    assert_eq!(listed(&mut peer, params).await, [DONE]);
}

#[tokio::test(start_paused = true)]
async fn a_prefix_pages_by_the_listing_limit() {
    let mut peer = seeded().await;

    let first = peer
        .ok("job.list", json!({ "idPrefix": "01BX", "limit": 2 }))
        .await;
    let params = json!({ "idPrefix": "01BX", "limit": 2, "cursor": first["nextCursor"] });
    let second = peer.ok("job.list", params).await;

    assert_eq!(ids(&first), [QUEUED, PAUSED]);
    assert_eq!(ids(&second), [DONE, FAILED]);
    assert!(second.get("nextCursor").is_none());
}

#[tokio::test(start_paused = true)]
async fn a_prefix_matching_none_gives_an_empty_page() {
    let mut peer = seeded().await;

    let page = peer.ok("job.list", json!({ "idPrefix": "7ZZZ" })).await;

    assert_eq!(ids(&page), Vec::<String>::new());
    assert_eq!(page["total"], json!(0));
    assert!(page.get("nextCursor").is_none());
}

#[tokio::test(start_paused = true)]
async fn a_prefix_out_of_bounds_or_outside_the_alphabet_is_refused() {
    let mut peer = seeded().await;
    let too_long = "0".repeat(27);

    for text in [
        "",
        "012",
        too_long.as_str(),
        "0123U",
        "0123I",
        "0123L",
        "0123O",
        "01 23",
        "0123-",
    ] {
        let response = peer.call("job.list", json!({ "idPrefix": text })).await;
        let error = response.error.expect("a refusal");
        assert_eq!(error.kind(), Some(ErrorKind::InvalidParams), "prefix {text:?}");
        assert_eq!(error.data["field"], "idPrefix", "prefix {text:?}");
    }
    let response = peer.call("job.list", json!({ "idPrefix": 1234 })).await;
    assert_eq!(
        response.error.expect("a refusal").kind(),
        Some(ErrorKind::InvalidParams)
    );
}

#[tokio::test(start_paused = true)]
async fn a_list_with_prefixes_gives_each_job_the_length_that_tells_it_apart() {
    let mut peer = seeded().await;

    let page = peer.ok("job.list", json!({ "fields": "withPrefix" })).await;

    let lengths: Vec<Value> = page["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| job["idPrefixLength"].clone())
        .collect();
    assert_eq!(ids(&page), [QUEUED, PAUSED, DONE, FAILED, ASIDE]);
    assert_eq!(lengths, [26, 26, 26, 26, 3].map(Value::from));
}

#[tokio::test(start_paused = true)]
async fn a_list_without_prefixes_carries_no_length() {
    let mut peer = seeded().await;

    let page = peer.ok("job.list", json!({})).await;

    assert!(page["jobs"][0].get("idPrefixLength").is_none(), "{page}");
}
