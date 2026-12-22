//! A database the schema before the stored sign-in challenge wrote opens,
//! and its failed jobs keep what they had.

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{FailureDetail, StatePort};
use bw_store_sqlite::SqliteStore;

/// The schema that added the stored sign-in challenge.
const CHALLENGE_SCHEMA: u32 = 16;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

/// A database at the schema before the latest, holding one job that failed
/// with `detail`.
fn before_challenges(path: &std::path::Path, job: JobId, detail: &str) {
    drop(SqliteStore::open(path).expect("open"));
    let connection = Connection::open(path).expect("raw open");
    // The search triggers call the store's function; the words do not
    // matter here.
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
        .execute_batch(
            "ALTER TABLE jobs DROP COLUMN error_challenge; ALTER TABLE jobs DROP COLUMN last_response;",
        )
        .expect("the column the latest schema added");
    connection
        .execute(
            "DELETE FROM refinery_schema_history WHERE version >= ?1",
            [CHALLENGE_SCHEMA],
        )
        .expect("history");
    let queue = QueueId::from_parts(1, 1).to_string();
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [&queue],
        )
        .expect("queue");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at, error_message, error_detail)
             VALUES (?1, ?2, 'a.bin', 'https://example.com/a.bin', 'failed:auth_required', 0, 'asked', ?3)",
            params![job.to_string(), queue, detail],
        )
        .expect("job");
}

#[tokio::test]
async fn a_job_that_failed_before_challenges_were_kept_reads_without_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let job = JobId::from_parts(1, 1);
    before_challenges(&path, job, "sign_in_needed");

    let store = SqliteStore::open(&path).expect("migrate");

    let read = store.job(job).await.expect("read").expect("kept");
    assert_eq!(read.error_detail, Some(FailureDetail::SignInNeeded));
    assert_eq!(read.error_challenge, None);
    assert_eq!(read.error_message.as_deref(), Some("asked"));
}
