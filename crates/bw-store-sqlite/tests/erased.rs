//! A request context deleted with its job is overwritten in the database,
//! not left in the free space of its page.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, SealedContext, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;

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
        context_revision: 0,
        ignores_content_digest: false,
        has_seen_content_digest: false,
    }
}

fn holds(dir: &std::path::Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir)
        .expect("read dir")
        .map(|entry| std::fs::read(entry.expect("entry").path()).expect("read"))
        .any(|bytes| bytes.windows(needle.len()).any(|window| window == needle))
}

#[tokio::test]
async fn a_deleted_context_is_overwritten_once_the_store_closes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let queue = QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    };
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

    store
        .commit(vec![StateWrite::DeleteJob(job.id)])
        .await
        .expect("delete");
    drop(store);

    assert!(!holds(dir.path(), SEALED), "the deleted context is still on disk");
}
