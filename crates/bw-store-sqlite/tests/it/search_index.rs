use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

fn main_queue() -> QueueRecord {
    QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

fn queued(queue: QueueId) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 1),
        queue,
        name: "ubuntu.iso".into(),
        input: Locator::parse("https://example.com/ubuntu.iso").expect("URL"),
        state: State::Queued,
        directory: None,
        total_bytes: Some(1_000),
        completed_bytes: 0,
        created_at: Timestamp(1),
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

/// Every block of the search index, which any write to it changes.
fn index_blocks(path: &std::path::Path) -> Vec<Vec<u8>> {
    let connection = Connection::open(path).expect("raw open");
    let mut statement = connection
        .prepare("SELECT block FROM jobs_fts_data ORDER BY id")
        .expect("prepare");
    let rows = statement.query_map([], |row| row.get(0)).expect("query");
    rows.collect::<Result<_, _>>().expect("blocks")
}

#[tokio::test]
async fn progress_and_state_writes_leave_the_search_index_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let queue = main_queue();
    let mut job = queued(queue.id);
    let writes = vec![StateWrite::PutQueue(queue), StateWrite::put_job(job.clone())];
    store.commit(writes).await.expect("commit");
    let indexed = index_blocks(&path);

    for completed in [100, 600, 1_000] {
        job.completed_bytes = completed;
        job.state = if completed == 1_000 {
            State::Complete
        } else {
            State::Active
        };
        store
            .commit(vec![StateWrite::put_job(job.clone())])
            .await
            .expect("checkpoint");
    }

    assert_eq!(index_blocks(&path), indexed);
}
