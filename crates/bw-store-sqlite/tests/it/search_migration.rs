use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, SortBy, StatePort};
use bw_core::search::SearchText;
use bw_store_sqlite::SqliteStore;
use rusqlite::{Connection, params};

/// A database at schema 1 holding one job named `name`.
fn schema_one_with_job(path: &std::path::Path, job: JobId, name: &str) {
    let mut connection = Connection::open(path).expect("raw open");
    let first =
        refinery::Migration::unapplied("V1__initial", include_str!("../../migrations/V1__initial.sql"))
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
        order: JobOrder::default(),
        after: None,
        limit: 10,
    };
    let jobs = store.find_jobs(&query).await.expect("find jobs").jobs;
    jobs.iter().map(|record| record.id).collect()
}

#[tokio::test]
async fn jobs_added_before_sorting_sort_by_their_folded_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let zeta = JobId::from_parts(1, 1);
    let alpha = JobId::from_parts(2, 2);
    schema_one_with_job(&path, zeta, "Zeta.bin");
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
             SELECT ?1, queue_id, 'ÄLPHA.bin', input, state, created_at FROM jobs",
            [alpha.to_string()],
        )
        .expect("second job");
    drop(connection);

    let store = SqliteStore::open(&path).expect("migrate");
    let query = JobQuery {
        filter: JobMatch::default(),
        order: JobOrder {
            by: SortBy::Name,
            direction: Direction::Ascending,
        },
        after: None,
        limit: 10,
    };
    let jobs = store.find_jobs(&query).await.expect("find jobs").jobs;

    assert_eq!(jobs.iter().map(|job| job.id).collect::<Vec<_>>(), [alpha, zeta]);
}

/// The sort name is kept by a trigger through `bw_sort_name`, which only
/// the store's connection has, so a write from elsewhere fails instead of
/// leaving the job without one.
#[tokio::test]
async fn a_job_written_past_the_store_is_refused_rather_than_left_unsorted() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    schema_one_with_job(&path, JobId::from_parts(1, 1), "Zeta.bin");
    drop(SqliteStore::open(&path).expect("migrate"));
    let connection = Connection::open(&path).expect("raw open");

    let written = connection.execute(
        "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
         SELECT ?1, queue_id, 'Alpha.bin', input, state, created_at FROM jobs",
        [JobId::from_parts(2, 2).to_string()],
    );

    let error = written.expect_err("no sort name without the store").to_string();
    assert!(error.contains("bw_sort_name"), "{error}");
}
