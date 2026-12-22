//! A database at an earlier schema, as an older engine left it, for the
//! tests of the migrations after it.

use std::path::Path;

use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

/// Every migration up to the newest one a test starts before.
const MIGRATIONS: [(&str, &str); 17] = [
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
    (
        "V15__job_category",
        include_str!("../../migrations/V15__job_category.sql"),
    ),
    (
        "V16__job_error_challenge",
        include_str!("../../migrations/V16__job_error_challenge.sql"),
    ),
    (
        "V17__job_last_response",
        include_str!("../../migrations/V17__job_last_response.sql"),
    ),
];

/// Opens `path` migrated to `schema`, with the search index fed each job's
/// name: only the store's own connection has the engine's search words.
pub fn at_schema(path: &Path, schema: usize) -> Connection {
    let mut connection = Connection::open(path).expect("raw open");
    connection
        .create_scalar_function(
            "bw_search_words",
            2,
            FunctionFlags::SQLITE_DETERMINISTIC,
            |call| call.get::<String>(0),
        )
        .expect("search words");
    let migrations: Vec<refinery::Migration> = MIGRATIONS[..schema]
        .iter()
        .map(|(name, sql)| refinery::Migration::unapplied(name, sql).expect("migration"))
        .collect();
    refinery::Runner::new(&migrations)
        .run(&mut connection)
        .expect("earlier schema");
    connection
}
