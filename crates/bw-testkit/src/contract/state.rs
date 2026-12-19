//! `StatePort`: records read back exactly, batches are atomic, deleting a
//! job takes its resources along, and search matches word prefixes.

use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State, StepIndex};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, ResourceRecord, StateErrorKind, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_core::validator::{InfoHash, Validator};

/// Runs the suite; `state` must start empty.
pub async fn run(state: &dyn StatePort) {
    records_read_back_exactly(state).await;
    resources_read_back_exactly(state).await;
    every_state_round_trips(state).await;
    failed_batches_change_nothing(state).await;
    deleting_a_job_removes_its_resources(state).await;
    settings_and_maps_are_replaced(state).await;
    search_matches_word_prefixes_newest_first(state).await;
    super::hosts::run(state).await;
    super::queues::run(state).await;
}

const MAIN: QueueId = QueueId::from_parts(1, 1);
const OTHER: QueueId = QueueId::from_parts(1, 2);

fn queue(id: QueueId, name: &str) -> QueueRecord {
    QueueRecord {
        id,
        name: name.to_owned(),
        max_active: 3,
        directory: None,
        is_paused: false,
    }
}

fn job(n: u64, queue: QueueId, name: &str, url: &str) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(n, u128::from(n)),
        queue,
        name: name.to_owned(),
        input: Locator::parse(url).expect("contract URL"),
        state: State::Queued,
        directory: None,
        total_bytes: Some(1 << 40),
        completed_bytes: n,
        created_at: Timestamp(1_700_000_000 + i64::try_from(n).expect("small n")),
        completed_at: None,
        position: i64::try_from(n).expect("small n"),
    }
}

fn resource(n: u64, job: JobId) -> ResourceRecord {
    ResourceRecord {
        id: ResourceId::from_parts(n, u128::from(n)),
        job,
        name: format!("part-{n}"),
        size: None,
        validator: None,
    }
}

async fn commit(state: &dyn StatePort, writes: Vec<StateWrite>) {
    state
        .commit(writes)
        .await
        .unwrap_or_else(|error| panic!("commit failed: {error}"));
}

async fn records_read_back_exactly(state: &dyn StatePort) {
    let mut first = job(1, MAIN, "first.iso", "https://example.com/first.iso");
    first.directory = Some(std::env::temp_dir().join("bitwire contract"));
    let mut second = job(
        2,
        OTHER,
        "second.zip",
        "magnet:?xt=urn:btih:c9e15763f722f23e98a29decdfae341b98d53056",
    );
    second.total_bytes = None;
    second.completed_at = Some(Timestamp(1_800_000_000));
    second.position = -7;
    commit(
        state,
        vec![
            StateWrite::PutQueue(queue(MAIN, "Main")),
            StateWrite::PutQueue(queue(OTHER, "Other")),
            StateWrite::PutJob(second.clone()),
            StateWrite::PutJob(first.clone()),
        ],
    )
    .await;

    assert_eq!(
        state.job(first.id).await.expect("job"),
        Some(first.clone()),
        "job did not read back"
    );
    assert_eq!(
        state.jobs(None).await.expect("jobs"),
        vec![second.clone(), first.clone()],
        "jobs not in position order"
    );
    assert_eq!(
        state.jobs(Some(OTHER)).await.expect("jobs"),
        vec![second],
        "queue filter"
    );
    assert_eq!(state.queues().await.expect("queues").len(), 2);
    assert_eq!(state.job(JobId::from_parts(9, 9)).await.expect("job"), None);
}

async fn resources_read_back_exactly(state: &dyn StatePort) {
    let owner = job(20, MAIN, "owner", "https://example.com/owner");
    let validators = [
        None,
        Some(Validator::StrongEtag("\"abc:1\"".to_owned())),
        Some(Validator::LastModified(Timestamp(1_700_000_000))),
        Some(Validator::InfoHash(InfoHash::V1([7; 20]))),
        Some(Validator::InfoHash(InfoHash::V2([9; 32]))),
        Some(Validator::Opaque("rev:42".to_owned())),
    ];
    let resources: Vec<ResourceRecord> = (200..)
        .zip(validators)
        .map(|(n, validator)| ResourceRecord {
            size: Some(n),
            validator,
            ..resource(n, owner.id)
        })
        .collect();
    let mut writes = vec![StateWrite::PutJob(owner.clone())];
    writes.extend(resources.iter().cloned().map(StateWrite::PutResource));
    commit(state, writes).await;

    let stored = state.resources(owner.id).await.expect("resources");

    assert_eq!(stored, resources, "resources did not read back");
    commit(state, vec![StateWrite::DeleteJob(owner.id)]).await;
}

async fn every_state_round_trips(state: &dyn StatePort) {
    let step = Some(StepIndex(2));
    let states = [
        State::Starting,
        State::Resolving,
        State::Active,
        State::Waiting,
        State::Verifying,
        State::PostProcessing { step: StepIndex(1) },
        State::Complete,
        State::Failed(Failure {
            kind: JobErrorKind::ChecksumMismatch,
            failed_step: None,
        }),
        State::Failed(Failure {
            kind: JobErrorKind::PostProcess,
            failed_step: step,
        }),
        State::Paused {
            reason: PauseReason::DiskFull,
            resume_step: None,
        },
        State::Paused {
            reason: PauseReason::InputRequired,
            resume_step: step,
        },
    ];
    for (n, expected) in (100..).zip(states) {
        let mut record = job(n, MAIN, "state", "https://example.com/state");
        record.state = expected;
        commit(state, vec![StateWrite::PutJob(record.clone())]).await;
        let stored = state.job(record.id).await.expect("job").expect("stored job");
        assert_eq!(stored.state, expected, "state did not round-trip");
        commit(state, vec![StateWrite::DeleteJob(record.id)]).await;
    }
}

async fn failed_batches_change_nothing(state: &dyn StatePort) {
    let valid = job(10, MAIN, "valid", "https://example.com/valid");
    let orphan = job(
        11,
        QueueId::from_parts(7, 7),
        "orphan",
        "https://example.com/orphan",
    );

    let error = state
        .commit(vec![
            StateWrite::PutJob(valid.clone()),
            StateWrite::PutJob(orphan),
        ])
        .await
        .expect_err("a job in a missing queue must fail the batch");

    assert_eq!(error.kind, StateErrorKind::MissingParent);
    assert_eq!(
        state.job(valid.id).await.expect("job"),
        None,
        "a failed batch was partly applied"
    );
}

async fn deleting_a_job_removes_its_resources(state: &dyn StatePort) {
    let doomed = job(20, MAIN, "doomed", "https://example.com/doomed");
    let part = resource(21, doomed.id);
    commit(
        state,
        vec![
            StateWrite::PutJob(doomed.clone()),
            StateWrite::PutResource(part.clone()),
            StateWrite::PutSegmentMap {
                resource: part.id,
                map: vec![1, 2, 3],
            },
        ],
    )
    .await;
    assert_eq!(
        state.resources(doomed.id).await.expect("resources"),
        vec![part.clone()]
    );

    commit(state, vec![StateWrite::DeleteJob(doomed.id)]).await;

    assert_eq!(state.job(doomed.id).await.expect("job"), None);
    assert!(
        state.resources(doomed.id).await.expect("resources").is_empty(),
        "resources outlived their job"
    );
    assert_eq!(
        state.segment_map(part.id).await.expect("map"),
        None,
        "segment map outlived its job"
    );
}

async fn settings_and_maps_are_replaced(state: &dyn StatePort) {
    let owner = job(30, MAIN, "owner", "https://example.com/owner");
    let part = resource(31, owner.id);
    commit(
        state,
        vec![
            StateWrite::PutJob(owner),
            StateWrite::PutResource(part.clone()),
            StateWrite::PutSegmentMap {
                resource: part.id,
                map: vec![1],
            },
            StateWrite::PutSegmentMap {
                resource: part.id,
                map: vec![2, 2],
            },
            StateWrite::PutSetting {
                key: "limits.global".into(),
                value: "1".into(),
            },
            StateWrite::PutSetting {
                key: "limits.global".into(),
                value: "2".into(),
            },
        ],
    )
    .await;

    assert_eq!(state.segment_map(part.id).await.expect("map"), Some(vec![2, 2]));
    assert_eq!(
        state.setting("limits.global").await.expect("setting").as_deref(),
        Some("2")
    );
    let deletes = ["limits.global", "missing"].map(|key| StateWrite::DeleteSetting(key.into()));
    commit(state, deletes.into()).await;
    assert_eq!(state.setting("limits.global").await.expect("setting"), None);
}

async fn search_matches_word_prefixes_newest_first(state: &dyn StatePort) {
    let older = job(40, MAIN, "Ubuntu Desktop", "https://releases.ubuntu.com/n");
    let newer = job(41, MAIN, "ubuntu server", "https://cdimage.example.org/s");
    commit(
        state,
        [&older, &newer].map(|job| StateWrite::PutJob(job.clone())).into(),
    )
    .await;

    assert_eq!(
        state.search("ubun").await.expect("search"),
        vec![newer.id, older.id]
    );
    assert_eq!(
        state.search("ubuntu releases").await.expect("search"),
        vec![older.id]
    );
    assert!(state.search("fedora").await.expect("search").is_empty());
}
