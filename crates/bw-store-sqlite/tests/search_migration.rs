use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{JobMatch, JobQuery, StatePort};
use bw_store_sqlite::SqliteStore;
use rusqlite::{Connection, params};

/// A database at schema 1 holding one job named `name`.
fn schema_one_with_job(path: &std::path::Path, job: JobId, name: &str) {
    let mut connection = Connection::open(path).expect("raw open");
    let first = refinery::Migration::unapplied("V1__initial", include_str!("../migrations/V1__initial.sql"))
        .expect("migration");
    refinery::Runner::new(&[first])
        .run(&mut connection)
        .expect("schema 1");
    let queue = QueueId::from_parts(1, 1).to_string();
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [&queue],
        )
        .expect("queue");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
             VALUES (?1, ?2, ?3, 'https://example.com/a.bin', 'queued', 0)",
            params![job.to_string(), queue, name],
        )
        .expect("job");
}

#[tokio::test]
async fn jobs_added_before_the_search_index_was_rebuilt_ignore_every_accent() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let job = JobId::from_parts(1, 1);
    schema_one_with_job(&path, job, "Tiếng Việt.txt");

    let store = SqliteStore::open(&path).expect("migrate");
    let filter = JobMatch {
        text: Some("tieng VIET".to_owned()),
        ..JobMatch::default()
    };
    let query = JobQuery {
        filter,
        after: None,
        limit: 10,
    };
    let found = store.find_jobs(&query).await.expect("find jobs");

    let ids: Vec<JobId> = found.iter().map(|record| record.id).collect();
    assert_eq!(ids, [job]);
}
