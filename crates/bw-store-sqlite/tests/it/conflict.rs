use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{JobPlacement, JobRecord, JobSource, JobStatus, QueueRecord, StatePort, StateWrite};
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
        source: JobSource {
            name: "a.iso".into(),
            ..JobRecord::queued(
                JOB,
                QUEUE,
                Locator::parse("https://example.com/a.iso").expect("URL"),
            )
            .source
        },
        status: JobStatus {
            created_at: Timestamp(1),
            ..JobRecord::queued(
                JOB,
                QUEUE,
                Locator::parse("https://example.com/a.iso").expect("URL"),
            )
            .status
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            conflict: ConflictPolicy::Overwrite.into(),
            ..JobRecord::queued(
                JOB,
                QUEUE,
                Locator::parse("https://example.com/a.iso").expect("URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JOB,
            QUEUE,
            Locator::parse("https://example.com/a.iso").expect("URL"),
        )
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
        source: JobSource {
            name: "b.iso".into(),
            ..read.clone().source
        },
        ..read.clone()
    };
    store
        .commit(vec![StateWrite::put_job(renamed)])
        .await
        .expect("save");

    assert_eq!(read.placement.conflict.policy, ConflictPolicy::Fail);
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

    assert_eq!(read.placement.conflict.policy, ConflictPolicy::Rename);
}

#[tokio::test]
async fn a_replaced_file_stays_replaced_and_an_older_row_has_its_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let replaced = JobRecord {
        placement: JobPlacement {
            is_file_replaced: true,
            ..job().placement
        },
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

    assert!(read.placement.is_file_replaced);
    assert!(!owned.placement.is_file_replaced);
}
