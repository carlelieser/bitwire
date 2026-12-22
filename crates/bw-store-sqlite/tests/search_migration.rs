use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{JobMatch, JobQuery, StatePort};
use bw_core::search::SearchText;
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
async fn jobs_added_before_the_search_index_was_rebuilt_are_found_by_search_words() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let job = JobId::from_parts(1, 1);
    schema_one_with_job(&path, job, "Tiếng Việt 東京タワー動画.txt");

    let store = SqliteStore::open(&path).expect("migrate");

    for text in ["tieng VIET", "動画"] {
        assert_eq!(found(&store, text).await, [job], "text {text:?}");
    }
}

async fn found(store: &SqliteStore, text: &str) -> Vec<JobId> {
    let filter = JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        ..JobMatch::default()
    };
    let query = JobQuery {
        filter,
        after: None,
        limit: 10,
    };
    let jobs = store.find_jobs(&query).await.expect("find jobs");
    jobs.iter().map(|record| record.id).collect()
}
