//! SQLite rewrites every index whose columns an UPDATE sets, changed or
//! not, so a checkpoint must set none of them.

use crate::support;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::ports::{StatePort, StateWrite};
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

const QUEUE: QueueId = QueueId::from_parts(1, 1);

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
    job.status.state = State::Active;
    job.content.total_bytes = Some(1 << 30);
    support::filled(&store, &[QUEUE], std::slice::from_ref(&job)).await;
    Connection::open(&path)
        .expect("raw open")
        .execute_batch(COUNT_INDEXED_WRITES)
        .expect("trigger");

    job.content.completed_bytes = 4_096;
    job.status.elapsed_seconds = 3;
    store
        .commit(vec![StateWrite::put_job(job.clone())])
        .await
        .expect("checkpoint");
    let checkpointed = store.job(job.id).await.expect("read").expect("stored");
    let after_checkpoint = indexed_writes(&path);
    job.status.state = State::Paused {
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
        (checkpointed.content.completed_bytes, checkpointed.status.elapsed_seconds),
        (4_096, 3)
    );
    assert_eq!(indexed_writes(&path), 1);
    assert_eq!(paused, job);
}
