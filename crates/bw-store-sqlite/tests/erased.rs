//! A request context deleted with its job is overwritten in the database,
//! not left in the free space of its page, and leaves the WAL at once, even
//! when the engine stopped before it could empty the WAL.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, SealedContext, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

const SEALED: &[u8] = b"sealed-context-bytes";

fn job(queue: QueueId) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 1),
        queue,
        name: "disk.iso".to_owned(),
        input: Locator::parse("https://example.com/disk.iso").expect("URL"),
        state: State::Queued,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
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
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        is_file_replaced: false,
        conflict: Default::default(),
    }
}

fn holds(dir: &std::path::Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir)
        .expect("read dir")
        .map(|entry| std::fs::read(entry.expect("entry").path()).expect("read"))
        .any(|bytes| bytes.windows(needle.len()).any(|window| window == needle))
}

fn queue() -> QueueRecord {
    QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        download_limit: None,
        position: 0,
    }
}

/// A job with a sealed context, committed to `store`.
async fn sealed_job(store: &SqliteStore) -> JobId {
    let queue = queue();
    let job = job(queue.id);
    let sealed = SealedContext {
        nonce: vec![7; 24],
        ciphertext: SEALED.to_vec(),
    };
    let writes = vec![
        StateWrite::PutQueue(queue),
        StateWrite::put_job(job.clone()),
        StateWrite::PutRequestContext { job: job.id, sealed },
    ];
    store.commit(writes).await.expect("commit");
    job.id
}

#[tokio::test]
async fn a_deleted_context_leaves_the_files_while_the_store_is_open() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let id = sealed_job(&store).await;
    assert!(holds(dir.path(), SEALED), "the context was written");

    store
        .commit(vec![StateWrite::DeleteJob(id)])
        .await
        .expect("delete");

    assert!(!holds(dir.path(), SEALED), "the deleted context is still on disk");
    drop(store);
}

#[tokio::test]
async fn a_context_deleted_just_before_a_crash_leaves_the_files_at_the_next_open() {
    let (dir, crashed) = (
        tempfile::tempdir().expect("dir"),
        tempfile::tempdir().expect("dir"),
    );
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let id = sealed_job(&store).await;
    drop(store);
    let connection = Connection::open(&path).expect("open");
    connection
        .execute_batch("PRAGMA wal_autocheckpoint = 0; PRAGMA secure_delete = ON;")
        .expect("configure");
    connection
        .execute("DELETE FROM request_ctx WHERE job_id = ?1", [id.to_string()])
        .expect("delete");
    for name in ["bitwire.db", "bitwire.db-wal"] {
        std::fs::copy(dir.path().join(name), crashed.path().join(name)).expect("copy");
    }
    assert!(holds(crashed.path(), SEALED), "the crash left the context behind");

    let store = SqliteStore::open(&crashed.path().join("bitwire.db")).expect("open");

    assert!(
        !holds(crashed.path(), SEALED),
        "the deleted context is still on disk"
    );
    drop((store, connection));
}
