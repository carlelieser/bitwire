//! `StatePort`: records read back exactly, batches are atomic, deleting a
//! job takes its resources and request context along, and search matches
//! word prefixes.

use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, ResourceRecord, StateErrorKind, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_core::validator::{InfoHash, Validator};

/// Runs the suite; `state` must start empty.
pub async fn run(state: &dyn StatePort) {
    super::records::run(state).await;
    super::checksums::run(state).await;
    super::contexts::run(state).await;
    super::log::run(state).await;
    resources_read_back_exactly(state).await;
    failed_batches_change_nothing(state).await;
    deleting_a_job_removes_its_resources(state).await;
    settings_and_maps_are_replaced(state).await;
    search_matches_word_prefixes_newest_first(state).await;
    super::hosts::run(state).await;
    super::queues::run(state).await;
}

pub(super) const MAIN: QueueId = QueueId::from_parts(1, 1);
pub(super) const OTHER: QueueId = QueueId::from_parts(1, 2);

pub(super) fn queue(id: QueueId, name: &str) -> QueueRecord {
    QueueRecord {
        id,
        name: name.to_owned(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

pub(super) fn job(n: u64, queue: QueueId, name: &str, url: &str) -> JobRecord {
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
        error_message: None,
        error_detail: None,
        context_revision: 0,
        disk_full: None,
        mime: None,
        has_ranges: None,
        started_at: None,
        retry_at: None,
        elapsed_seconds: 0,
        position: i64::try_from(n).expect("small n"),
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
    }
}

pub(super) fn resource(n: u64, job: JobId) -> ResourceRecord {
    ResourceRecord {
        id: ResourceId::from_parts(n, u128::from(n)),
        job,
        name: format!("part-{n}"),
        size: None,
        validator: None,
    }
}

pub(super) async fn commit(state: &dyn StatePort, writes: Vec<StateWrite>) {
    state
        .commit(writes)
        .await
        .unwrap_or_else(|error| panic!("commit failed: {error}"));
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
    let mut writes = vec![StateWrite::put_job(owner.clone())];
    writes.extend(resources.iter().cloned().map(StateWrite::PutResource));
    commit(state, writes).await;

    let stored = state.resources(owner.id).await.expect("resources");

    assert_eq!(stored, resources, "resources did not read back");
    commit(state, vec![StateWrite::DeleteJob(owner.id)]).await;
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
            StateWrite::put_job(valid.clone()),
            StateWrite::put_job(orphan),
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
            StateWrite::put_job(doomed.clone()),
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
            StateWrite::put_job(owner),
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
        [&older, &newer]
            .map(|job| StateWrite::put_job(job.clone()))
            .into(),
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
