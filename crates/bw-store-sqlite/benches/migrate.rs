//! What schema v18 (the job list's sort columns and indexes) costs a
//! database of 100,000 and 1,000,000 jobs: the time to migrate one at
//! schema 17 as the engine does at startup, its backup copy included, and
//! the bytes it adds.

use std::path::Path;
use std::time::Instant;

use bw_store_sqlite::SqliteStore;
use bw_testkit::bench;
use rusqlite::Connection;
use tokio::runtime::Runtime;

mod support;

/// Takes a database back to schema 17, as one written before v18: v19,
/// the completion order, goes first.
const TO_SCHEMA_17: &str = "
    DROP INDEX jobs_complete_order; DROP INDEX jobs_complete_age;
    ALTER TABLE jobs DROP COLUMN completion_seq; ALTER TABLE jobs DROP COLUMN ages_from;
    DELETE FROM refinery_schema_history WHERE version = 19;
    DELETE FROM settings WHERE key = 'history.completions';
    DROP TRIGGER jobs_name_key_insert; DROP TRIGGER jobs_name_key_update;
    DROP TRIGGER checksums_key_insert; DROP TRIGGER checksums_key_update;
    DROP TRIGGER checksums_key_delete; DROP TRIGGER jobs_checksum_key_update;
    DROP INDEX jobs_by_state; DROP INDEX jobs_by_state_added; DROP INDEX jobs_by_state_rank;
    DROP INDEX jobs_by_queue; DROP INDEX jobs_by_added; DROP INDEX jobs_by_size;
    DROP INDEX jobs_by_name; DROP INDEX jobs_by_checksum; DROP INDEX jobs_by_category;
    CREATE INDEX jobs_category ON jobs (category);
    ALTER TABLE jobs DROP COLUMN state_rank; ALTER TABLE jobs DROP COLUMN state_name;
    ALTER TABLE jobs DROP COLUMN size_key; ALTER TABLE jobs DROP COLUMN name_key;
    ALTER TABLE jobs DROP COLUMN checksum_key;
    DELETE FROM refinery_schema_history WHERE version = 18;";

/// The database's size once compacted, in bytes.
fn compacted_size(path: &Path) -> u64 {
    let connection = Connection::open(path).expect("raw open");
    connection.execute_batch("VACUUM;").expect("vacuum");
    drop(connection);
    std::fs::metadata(path).expect("size").len()
}

fn measure(runtime: &Runtime, jobs: u64) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bench.db");
    let store = SqliteStore::open(&path).expect("open");
    support::fill(&store, runtime, jobs);
    drop(store);
    let connection = Connection::open(&path).expect("raw open");
    connection.execute_batch(TO_SCHEMA_17).expect("to schema 17");
    drop(connection);
    let before = compacted_size(&path);

    let started = Instant::now();
    let store = SqliteStore::open(&path).expect("migrate");
    let took = started.elapsed();
    drop(store);

    let size = jobs / 1_000;
    let added = compacted_size(&path).saturating_sub(before);
    bench::report(
        &format!("store/migrate_v18_{size}k"),
        took.as_secs_f64() * 1_000.0,
        "ms",
    );
    let bytes = |count: u64| f64::from(u32::try_from(count).expect("under 4 GB"));
    let per_100k = bytes(added * 100_000 / jobs);
    bench::report(
        &format!("store/v18_bytes_per_100k_jobs_{size}k"),
        per_100k,
        "bytes",
    );
    bench::report(&format!("store/v17_bytes_{size}k"), bytes(before), "bytes");
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("runtime");
    measure(&runtime, 100_000);
    measure(&runtime, 1_000_000);
}
