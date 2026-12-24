//! `StatePort` queues: a queue's folder, paused flag, download limit, and
//! position read back, queues list by position and then oldest first, and a queue jobs
//! are still in cannot be deleted.

use std::path::PathBuf;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StateErrorKind, StatePort, StateWrite};
use bw_core::time::Timestamp;

const OLDER: QueueId = QueueId::from_parts(5, 1);
const NEWER: QueueId = QueueId::from_parts(5, 2);

fn queue(id: QueueId, name: &str) -> QueueRecord {
    QueueRecord {
        id,
        name: name.to_owned(),
        max_active: 2,
        directory: None,
        is_paused: false,
        position: 7,
        download_limit: None,
    }
}

fn job(queue: QueueId) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(5, 1),
        queue,
        name: "queued.bin".to_owned(),
        input: Locator::parse("https://example.com/queued.bin").expect("fixture URL"),
        state: State::Queued,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(5),
        completed_at: None,
        completion: None,
        ages_from: None,
        ageing_at: None,
        error_message: None,
        error_detail: None,
        error_challenge: None,
        context_revision: 0,
        disk_full: None,
        mime: None,
        has_ranges: None,
        started_at: None,
        retry_at: None,
        elapsed_seconds: 0,
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        download_limit: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
        conflict: Default::default(),
    }
}

/// `state` may hold other suites' queues, all older than these and at
/// lower positions.
pub async fn run(state: &dyn StatePort) {
    queues_read_back_by_position_then_oldest_first(state).await;
    a_queue_with_jobs_is_not_deleted(state).await;
}

async fn queues_read_back_by_position_then_oldest_first(state: &dyn StatePort) {
    let folder = if cfg!(windows) { r"C:\nightly" } else { "/nightly" };
    let newer = QueueRecord {
        directory: Some(PathBuf::from(folder)),
        is_paused: true,
        download_limit: Some(2_000_000),
        ..queue(NEWER, "A newer queue")
    };
    let older = queue(OLDER, "Z older queue");
    let writes = vec![
        StateWrite::PutQueue(newer.clone()),
        StateWrite::PutQueue(older.clone()),
    ];
    state.commit(writes).await.expect("commit");

    let queues = state.queues().await.expect("queues");
    assert_eq!(
        queues[queues.len() - 2..],
        [older.clone(), newer.clone()],
        "the same position lists oldest first, read back exactly"
    );

    let first = QueueRecord {
        position: 6,
        ..newer.clone()
    };
    state
        .commit(vec![StateWrite::PutQueue(first.clone())])
        .await
        .expect("commit");
    let queues = state.queues().await.expect("queues");
    assert_eq!(
        queues[queues.len() - 2..],
        [first, older],
        "a lower position lists first"
    );
}

async fn a_queue_with_jobs_is_not_deleted(state: &dyn StatePort) {
    state
        .commit(vec![StateWrite::put_job(job(OLDER))])
        .await
        .expect("commit");
    let refused = state.commit(vec![StateWrite::DeleteQueue(OLDER)]).await;
    assert_eq!(
        refused.map_err(|error| error.kind),
        Err(StateErrorKind::MissingParent)
    );

    let moved = vec![StateWrite::put_job(job(NEWER)), StateWrite::DeleteQueue(OLDER)];
    state.commit(moved).await.expect("a queue no job is in deletes");
    let ids: Vec<QueueId> = state
        .queues()
        .await
        .expect("queues")
        .iter()
        .map(|queue| queue.id)
        .collect();
    assert!(!ids.contains(&OLDER) && ids.contains(&NEWER));
    state
        .commit(vec![StateWrite::DeleteJob(job(NEWER).id)])
        .await
        .expect("clean up");
}
