//! Jobs stored before the schema with categories get a category from the built-in rules
//! when the store opens, by their name, else their media type.

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::StatePort;
use bw_store_sqlite::{SqliteStore, current_schema, latest_schema};
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

const BEFORE_CATEGORIES: [(&str, &str); 14] = [
    ("V1__initial", include_str!("../../migrations/V1__initial.sql")),
    (
        "V2__job_position",
        include_str!("../../migrations/V2__job_position.sql"),
    ),
    (
        "V3__job_error_message",
        include_str!("../../migrations/V3__job_error_message.sql"),
    ),
    (
        "V4__job_probe",
        include_str!("../../migrations/V4__job_probe.sql"),
    ),
    (
        "V5__job_elapsed",
        include_str!("../../migrations/V5__job_elapsed.sql"),
    ),
    (
        "V6__job_disk_full",
        include_str!("../../migrations/V6__job_disk_full.sql"),
    ),
    (
        "V7__job_retry_at",
        include_str!("../../migrations/V7__job_retry_at.sql"),
    ),
    (
        "V8__queue_position",
        include_str!("../../migrations/V8__queue_position.sql"),
    ),
    (
        "V9__job_checksums",
        include_str!("../../migrations/V9__job_checksums.sql"),
    ),
    ("V10__job_log", include_str!("../../migrations/V10__job_log.sql")),
    (
        "V11__job_content_digest",
        include_str!("../../migrations/V11__job_content_digest.sql"),
    ),
    (
        "V12__job_seen_content_digest",
        include_str!("../../migrations/V12__job_seen_content_digest.sql"),
    ),
    (
        "V13__job_error_detail",
        include_str!("../../migrations/V13__job_error_detail.sql"),
    ),
    (
        "V14__jobs_search_words",
        include_str!("../../migrations/V14__jobs_search_words.sql"),
    ),
];

/// Names and media types of the stored jobs, with the category each gets.
const STORED: [(&str, Option<&str>, &str); 5] = [
    ("film.MKV", None, "video"),
    ("report", Some("application/pdf; charset=binary"), "documents"),
    ("setup.exe", Some("application/pdf"), "programs"),
    ("notes.unknown", Some("application/octet-stream"), "other"),
    ("README", None, "other"),
];

/// The schema before categories, with its search index fed each job's
/// name: only the store's own connection has the engine's search words.
fn schema_fourteen_with_jobs(path: &std::path::Path) -> Vec<JobId> {
    let mut connection = Connection::open(path).expect("raw open");
    connection
        .create_scalar_function(
            "bw_search_words",
            2,
            FunctionFlags::SQLITE_DETERMINISTIC,
            |call| call.get::<String>(0),
        )
        .expect("search words");
    let migrations: Vec<refinery::Migration> = BEFORE_CATEGORIES
        .iter()
        .map(|(name, sql)| refinery::Migration::unapplied(name, sql).expect("migration"))
        .collect();
    refinery::Runner::new(&migrations)
        .run(&mut connection)
        .expect("schema 14");
    let queue = QueueId::from_parts(1, 1).to_string();
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [&queue],
        )
        .expect("queue");
    let ids: Vec<JobId> = (1..)
        .take(STORED.len())
        .map(|n| JobId::from_parts(n, 1))
        .collect();
    for (id, (name, mime, _)) in ids.iter().zip(STORED) {
        connection
            .execute(
                "INSERT INTO jobs (id, queue_id, name, input, state, created_at, mime) VALUES (?1, ?2, ?3, 'https://example.com/a', 'complete', 0, ?4)",
                rusqlite::params![id.to_string(), queue, name, mime],
            )
            .expect("job");
    }
    ids
}

#[tokio::test]
async fn jobs_stored_before_categories_are_sorted_by_the_built_in_rules() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let ids = schema_fourteen_with_jobs(&path);

    let store = SqliteStore::open(&path).expect("migrate");

    for (id, (name, _, expected)) in ids.into_iter().zip(STORED) {
        let job = store.job(id).await.expect("read").expect("job");
        assert_eq!(job.category, expected, "{name}");
        assert!(!job.is_category_chosen, "{name}");
        assert!(!job.is_folder_by_category, "{name}");
    }
    let connection = Connection::open(&path).expect("raw open");
    assert_eq!(current_schema(&connection).expect("schema"), latest_schema());
}

#[tokio::test]
async fn a_row_without_a_category_reads_as_the_built_in_rules_sort_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let ids = schema_fourteen_with_jobs(&path);
    let store = SqliteStore::open(&path).expect("migrate");
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute("UPDATE jobs SET category = NULL", [])
        .expect("clear");

    let jobs = store.jobs(None).await.expect("read");

    let categories: Vec<&str> = jobs.iter().map(|job| job.category.as_str()).collect();
    let expected: Vec<&str> = STORED.iter().map(|(_, _, category)| *category).collect();
    assert_eq!(categories, expected);
    assert_eq!(jobs.len(), ids.len());
}
