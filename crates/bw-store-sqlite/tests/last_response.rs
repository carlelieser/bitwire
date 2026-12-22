//! A job's last probe response is stored with it, redacted, and a database
//! from before it opens with jobs that have none.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;

/// The schema that added the stored last response.
const RESPONSE_SCHEMA: u32 = 17;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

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

fn job(last_response: Option<ProbeResponse>) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 1),
        queue: queue().id,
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
        error_challenge: None,
        last_response,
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
    }
}

#[tokio::test]
async fn a_stored_response_reads_back_and_goes_with_its_job() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let response = ProbeResponse::capture(
        206,
        [("content-type", &b"text/plain"[..]), ("set-cookie", b"a=b")],
    );
    let writes = vec![
        StateWrite::PutQueue(queue()),
        StateWrite::put_job(job(Some(response.clone()))),
    ];
    store.commit(writes).await.expect("commit");
    let id = JobId::from_parts(1, 1);

    let read = store.job(id).await.expect("read").expect("kept");
    assert_eq!(read.last_response, Some(response));

    store
        .commit(vec![StateWrite::DeleteJob(id)])
        .await
        .expect("delete");
    assert!(store.job(id).await.expect("read").is_none());
}

#[tokio::test]
async fn a_job_stored_before_responses_were_kept_reads_without_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    drop(SqliteStore::open(&path).expect("open"));
    let connection = Connection::open(&path).expect("raw open");
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
        .execute_batch("ALTER TABLE jobs DROP COLUMN last_response;")
        .expect("the column the latest schema added");
    connection
        .execute(
            "DELETE FROM refinery_schema_history WHERE version >= ?1",
            [RESPONSE_SCHEMA],
        )
        .expect("history");
    let queue = queue().id.to_string();
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [&queue],
        )
        .expect("queue");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
             VALUES (?1, ?2, 'a.bin', 'https://example.com/a.bin', 'queued', 0)",
            params![JobId::from_parts(1, 1).to_string(), queue],
        )
        .expect("job");
    drop(connection);

    let store = SqliteStore::open(&path).expect("migrate");

    let read = store
        .job(JobId::from_parts(1, 1))
        .await
        .expect("read")
        .expect("kept");
    assert_eq!(read.last_response, None);
}
