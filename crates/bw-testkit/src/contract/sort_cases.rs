//! The orders in `api/sort-cases.json`, which the preview's fake engine
//! runs too: each case's jobs come in its pages, a page after the last
//! one's cursor, as jobs and as ids, the first page with the total.

use bw_core::checksum::{Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, JobState, PauseReason, State, StepIndex};
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, JobRecord, SortBy, StatePort, StateWrite};
use bw_core::time::Timestamp;
use serde_json::Value;

use super::state::{commit, job, queue};

const CASES: &str = include_str!("../../../../api/sort-cases.json");
const CASED: QueueId = QueueId::from_parts(12, 1);

/// Runs the suite; no other suite uses its queue.
pub async fn run(state: &dyn StatePort) {
    let cases: Value = serde_json::from_str(CASES).expect("the file lists cases");
    let jobs: Vec<JobRecord> = listed(&cases["jobs"]).iter().map(record).collect();
    seed(state, &jobs).await;
    for case in listed(&cases["orders"]) {
        let about = case["about"].as_str().expect("about");
        let order = case.get("sort").map_or_else(JobOrder::default, order);
        let limit = case["limit"].as_u64().expect("limit");
        let query = JobQuery {
            filter: JobMatch {
                queue: Some(CASED),
                ..JobMatch::default()
            },
            order,
            after: None,
            limit: usize::try_from(limit).expect("small"),
        };
        let expected: Vec<Vec<String>> = serde_json::from_value(case["pages"].clone()).expect("pages");
        assert_eq!(pages(state, query.clone(), &jobs).await, expected, "{about}");
        assert_eq!(id_pages(state, query, &jobs).await, expected, "ids, {about}");
    }
}

fn listed(value: &Value) -> &Vec<Value> {
    value.as_array().expect("a list")
}

fn record(case: &Value) -> JobRecord {
    let mut record = job(
        0,
        CASED,
        case["name"].as_str().expect("name"),
        "https://example.com/case",
    );
    record.id = case["id"].as_str().expect("id").parse().expect("a job id");
    record.created_at = Timestamp(case["addedAt"].as_i64().expect("addedAt"));
    record.total_bytes = case["totalBytes"].as_u64();
    record.position = case["position"].as_i64().expect("position");
    record.state = state_of(&case["state"]);
    record.checksums = listed(&case["checksums"]).iter().map(checksum).collect();
    record.ignores_content_digest = record
        .checksums
        .iter()
        .any(|sum| sum.scope != ChecksumScope::WholeFile);
    record
}

/// A state of the named kind, with any details it needs.
fn state_of(name: &Value) -> State {
    let kind: JobState = serde_json::from_value(name.clone()).expect("a state");
    match kind {
        JobState::Queued => State::Queued,
        JobState::Starting => State::Starting,
        JobState::Resolving => State::Resolving,
        JobState::Active => State::Active,
        JobState::Waiting => State::Waiting,
        JobState::Verifying => State::Verifying,
        JobState::PostProcessing => State::PostProcessing { step: StepIndex(0) },
        JobState::Complete => State::Complete,
        JobState::Failed => State::Failed(Failure {
            kind: JobErrorKind::Network,
            failed_step: None,
        }),
        JobState::Paused => State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        },
    }
}

/// A checksum with the status the window shows: `ignored` is a piece of
/// a job that stopped checking `Content-Digest`, and `unsupported` is
/// stored as unverified, as the store cannot know the verifiers.
fn checksum(status: &Value) -> Checksum {
    let mut checksum = Checksum::from_text(&"ab".repeat(32), ChecksumOrigin::User).expect("SHA-256");
    match status.as_str().expect("a status") {
        "verified" => checksum.actual = Some(checksum.expected.clone()),
        "mismatch" => checksum.actual = Digest::from_hex(&"00".repeat(32)),
        "ignored" => checksum.scope = ChecksumScope::Range(0..10),
        "unverified" | "unsupported" => return checksum,
        other => panic!("no checksum status {other}"),
    }
    checksum.verified_at = Some(Timestamp(9));
    checksum
}

fn order(sort: &Value) -> JobOrder {
    let by = match sort["by"].as_str().expect("by") {
        "added" => SortBy::Added,
        "name" => SortBy::Name,
        "size" => SortBy::Size,
        "state" => SortBy::State,
        "checksum" => SortBy::Checksum,
        "position" => SortBy::Position,
        other => panic!("no sort {other}"),
    };
    let direction = match sort["direction"].as_str().expect("direction") {
        "ascending" => Direction::Ascending,
        _ => Direction::Descending,
    };
    JobOrder { by, direction }
}

async fn seed(state: &dyn StatePort, jobs: &[JobRecord]) {
    let mut writes = vec![StateWrite::PutQueue(queue(CASED, "Cased"))];
    writes.extend(jobs.iter().map(|job| StateWrite::put_job(job.clone())));
    writes.extend(jobs.iter().map(|job| StateWrite::PutChecksums {
        job: job.id,
        checksums: job.checksums.clone(),
    }));
    commit(state, writes).await;
}

fn names(ids: impl Iterator<Item = JobId>, jobs: &[JobRecord]) -> Vec<String> {
    ids.map(|id| {
        let job = jobs.iter().find(|job| job.id == id).expect("a case's job");
        job.name.clone()
    })
    .collect()
}

/// Every page of `query` as names, each after the cursor the last one
/// carries while more follow; only the first carries the total.
async fn pages(state: &dyn StatePort, mut query: JobQuery, jobs: &[JobRecord]) -> Vec<Vec<String>> {
    let mut pages = Vec::new();
    loop {
        assert!(pages.len() <= jobs.len(), "pages never end");
        let page = state.list_jobs(&query).await.expect("list jobs");
        let total = u64::try_from(jobs.len()).expect("small");
        assert_eq!(page.total, query.after.is_none().then_some(total));
        pages.push(names(page.items.iter().map(|job| job.id), jobs));
        let Some(next) = page.next else {
            return pages;
        };
        query.after = Some(next);
    }
}

/// Every page of `query` as ids, each after the cursor the last one
/// carries while more follow.
async fn id_pages(state: &dyn StatePort, mut query: JobQuery, jobs: &[JobRecord]) -> Vec<Vec<String>> {
    let mut pages = Vec::new();
    loop {
        assert!(pages.len() <= jobs.len(), "pages never end");
        let page = state.list_job_ids(&query).await.expect("list job ids");
        pages.push(names(page.items.iter().map(|cursor| cursor.id), jobs));
        let Some(next) = page.next else {
            return pages;
        };
        query.after = Some(next);
    }
}
