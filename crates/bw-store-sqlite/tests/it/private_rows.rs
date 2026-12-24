//! A private job's row (FEATURES F-7.3) leaves every file of the data
//! folder once it is deleted, the WAL included, even with no request
//! context to erase; an ordinary job's deletion leaves the WAL to the idle
//! checkpoint.

use std::path::Path;

use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;

/// One word, as the search index holds the words of a name.
const NAME: &str = "sentinelname.iso";

fn job(n: u64) -> JobRecord {
    JobRecord {
        name: NAME.to_owned(),
        created_at: Timestamp(1),
        category: bw_core::category::OTHER.to_owned(),
        ..JobRecord::queued(
            JobId::from_parts(n, u128::from(n)),
            QueueId::from_parts(1, 1),
            Locator::parse("https://sentinelhost.example/sentinelpath?sentinelquery").expect("URL"),
        )
    }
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

fn wal_len(dir: &Path) -> u64 {
    std::fs::metadata(dir.join("bitwire.db-wal")).map_or(0, |meta| meta.len())
}

/// `job` stored in a new store at `dir`, then deleted.
async fn stored_then_deleted(dir: &Path, job: JobRecord) -> SqliteStore {
    let store = SqliteStore::open(&dir.join("bitwire.db")).expect("open");
    let writes = vec![StateWrite::PutQueue(queue()), StateWrite::put_job(job.clone())];
    store.commit(writes).await.expect("store");
    store
        .commit(vec![StateWrite::DeleteJob(job.id)])
        .await
        .expect("delete");
    store
}

#[tokio::test]
async fn deleting_a_public_job_without_a_context_leaves_the_wal_to_the_idle_checkpoint() {
    let dir = tempfile::tempdir().expect("temp dir");

    let store = stored_then_deleted(dir.path(), job(1)).await;

    assert!(wal_len(dir.path()) > 0, "the WAL was emptied");
    drop(store);
}
