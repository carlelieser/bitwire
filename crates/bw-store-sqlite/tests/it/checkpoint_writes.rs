//! A checkpoint changes a job's progress and nothing an index or a
//! trigger reads, so its write sets none of those columns: SQLite
//! rewrites every index whose columns an UPDATE sets, changed or not.

use crate::support;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::ports::{StatePort, StateWrite};
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

const QUEUE: QueueId = QueueId::from_parts(1, 1);

/// Counts each write that sets a column an index of `jobs` holds, or one
/// the job list's generated columns or a trigger reads.
const COUNT_INDEXED_WRITES: &str = "
    CREATE TABLE indexed_writes (job_id TEXT);
    CREATE TRIGGER count_indexed_writes
    AFTER UPDATE OF queue_id, name, input, state, total_bytes, created_at, position,
        ignores_content_digest, category ON jobs
    BEGIN INSERT INTO indexed_writes VALUES (NEW.id); END;";

fn indexed_writes(path: &std::path::Path) -> i64 {
    let connection = Connection::open(path).expect("raw open");
    connection
        .query_row("SELECT count(*) FROM indexed_writes", [], |row| row.get(0))
        .expect("count")
}

#[tokio::test]
async fn a_checkpoint_sets_no_column_an_index_reads_and_a_state_change_does() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let mut job = support::job(JobId::from_parts(1, 1), QUEUE);
    job.state = State::Active;
    job.total_bytes = Some(1 << 30);
    support::filled(&store, &[QUEUE], std::slice::from_ref(&job)).await;
    Connection::open(&path)
        .expect("raw open")
        .execute_batch(COUNT_INDEXED_WRITES)
        .expect("trigger");

    job.completed_bytes = 4_096;
    job.elapsed_seconds = 3;
    store
        .commit(vec![StateWrite::put_job(job.clone())])
        .await
        .expect("checkpoint");
    let checkpointed = store.job(job.id).await.expect("read").expect("stored");
    let after_checkpoint = indexed_writes(&path);
    job.state = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    store
        .commit(vec![StateWrite::put_job(job.clone())])
        .await
        .expect("pause");
    let paused = store.job(job.id).await.expect("read").expect("stored");

    assert_eq!(after_checkpoint, 0);
    assert_eq!(
        (checkpointed.completed_bytes, checkpointed.elapsed_seconds),
        (4_096, 3)
    );
    assert_eq!(indexed_writes(&path), 1);
    assert_eq!(paused, job);
}
