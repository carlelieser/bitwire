//! A request context deleted with its job, or replaced by another, is
//! overwritten in the database, not left in the free space of its page, and
//! leaves the WAL at once, even when the engine stopped before it could
//! empty the WAL.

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

fn sealed(ciphertext: &[u8]) -> SealedContext {
    SealedContext {
        nonce: vec![7; 24],
        ciphertext: ciphertext.to_vec(),
    }
}

/// A job with `ciphertext` as its sealed context, committed to `store`.
async fn job_sealed_as(store: &SqliteStore, ciphertext: &[u8]) -> JobId {
    let queue = queue();
    let job = job(queue.id);
    let writes = vec![
        StateWrite::PutQueue(queue),
        StateWrite::put_job(job.clone()),
        StateWrite::PutRequestContext {
            job: job.id,
            sealed: sealed(ciphertext),
        },
    ];
    store.commit(writes).await.expect("commit");
    job.id
}

async fn sealed_job(store: &SqliteStore) -> JobId {
    job_sealed_as(store, SEALED).await
}

/// Replaces the job's sealed `original` with `replacement` and reports
/// whether any of `SEALED`, which `original` is made of, is still anywhere
/// in the data folder.
async fn replacing_leaves_trace(original: &[u8], replacement: &[u8]) -> bool {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let id = job_sealed_as(&store, original).await;
    assert!(holds(dir.path(), SEALED), "the context was written");
    let replace = StateWrite::PutRequestContext {
        job: id,
        sealed: sealed(replacement),
    };

    store.commit(vec![replace]).await.expect("replace");

    let stored = store.request_context(id).await.expect("read").expect("row");
    assert_eq!(stored.ciphertext, replacement);
    let has_trace = holds(dir.path(), SEALED);
    drop(store);
    has_trace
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
async fn a_shorter_replacement_leaves_no_trace_of_the_context_it_replaced() {
    assert!(
        !replacing_leaves_trace(SEALED, b"short-new").await,
        "the replaced context is still on disk"
    );
}

#[tokio::test]
async fn a_replacement_of_the_same_size_leaves_no_trace_of_the_context_it_replaced() {
    let replacement = vec![b'n'; SEALED.len()];

    assert!(
        !replacing_leaves_trace(SEALED, &replacement).await,
        "the replaced context is still on disk"
    );
}

#[tokio::test]
async fn a_replacement_spilling_past_its_page_leaves_no_trace_of_the_context_it_replaced() {
    let replacement = vec![b'n'; 20_000];

    assert!(
        !replacing_leaves_trace(SEALED, &replacement).await,
        "the replaced context is still on disk"
    );
}

#[tokio::test]
async fn a_replaced_context_that_spilled_past_its_page_leaves_no_trace() {
    let original = SEALED.repeat(1_000);

    assert!(
        !replacing_leaves_trace(&original, b"short-new").await,
        "the replaced context is still on disk"
    );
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

#[tokio::test]
async fn a_context_updated_in_place_just_before_a_crash_leaves_the_files_at_the_next_open() {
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
        .execute(
            "UPDATE request_ctx SET ciphertext = ?1 WHERE job_id = ?2",
            rusqlite::params![b"short-new".to_vec(), id.to_string()],
        )
        .expect("update");
    for name in ["bitwire.db", "bitwire.db-wal"] {
        std::fs::copy(dir.path().join(name), crashed.path().join(name)).expect("copy");
    }
    assert!(holds(crashed.path(), SEALED), "the crash left the context behind");

    let store = SqliteStore::open(&crashed.path().join("bitwire.db")).expect("open");

    assert!(
        !holds(crashed.path(), SEALED),
        "the replaced context is still on disk"
    );
    drop((store, connection));
}
