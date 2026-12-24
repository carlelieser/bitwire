//! A job's stored conflict policy: a value this version does not know never
//! makes the job unreadable, and saving the job keeps it. So is the mark
//! that another job's download replaced its file.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

const QUEUE: QueueId = QueueId::from_parts(1, 1);
const JOB: JobId = JobId::from_parts(1, 1);

fn queue() -> QueueRecord {
    QueueRecord {
        id: QUEUE,
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

fn job() -> JobRecord {
    JobRecord {
        id: JOB,
        queue: QUEUE,
        name: "a.iso".into(),
        input: Locator::parse("https://example.com/a.iso").expect("URL"),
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
        conflict: ConflictPolicy::Overwrite.into(),
    }
}

fn stored_options(path: &std::path::Path) -> String {
    let connection = Connection::open(path).expect("raw open");
    connection
        .query_row(
            "SELECT options FROM jobs WHERE id = ?1",
            [JOB.to_string()],
            |row| row.get(0),
        )
        .expect("options")
}

#[tokio::test]
async fn an_unknown_stored_policy_reads_as_fail_and_is_saved_as_it_was() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let writes = vec![StateWrite::PutQueue(queue()), StateWrite::put_job(job())];
    store.commit(writes).await.expect("commit");
    let later = r#"{"conflict":{"ask":"first"}}"#;
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute(
            "UPDATE jobs SET options = ?1 WHERE id = ?2",
            [later, &JOB.to_string()],
        )
        .expect("store a later version's policy");
    drop(connection);

    let read = store.job(JOB).await.expect("readable").expect("present");
    let renamed = JobRecord {
        name: "b.iso".into(),
        ..read.clone()
    };
    store
        .commit(vec![StateWrite::put_job(renamed)])
        .await
        .expect("save");

    assert_eq!(read.conflict.policy, ConflictPolicy::Fail);
    assert_eq!(stored_options(&path), later);
}

#[tokio::test]
async fn a_job_stored_before_jobs_kept_a_policy_keeps_rename() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let writes = vec![StateWrite::PutQueue(queue()), StateWrite::put_job(job())];
    store.commit(writes).await.expect("commit");
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute("UPDATE jobs SET options = '{}' WHERE id = ?1", [JOB.to_string()])
        .expect("store an older version's options");
    drop(connection);

    let read = store.job(JOB).await.expect("readable").expect("present");

    assert_eq!(read.conflict.policy, ConflictPolicy::Rename);
}

#[tokio::test]
async fn a_replaced_file_stays_replaced_and_an_older_row_has_its_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let replaced = JobRecord {
        is_file_replaced: true,
        ..job()
    };
    let writes = vec![StateWrite::PutQueue(queue()), StateWrite::put_job(replaced)];
    store.commit(writes).await.expect("commit");
    let read = store.job(JOB).await.expect("readable").expect("present");
    store
        .commit(vec![StateWrite::put_job(job())])
        .await
        .expect("save");

    let owned = store.job(JOB).await.expect("readable").expect("present");

    assert!(read.is_file_replaced);
    assert!(!owned.is_file_replaced);
}
