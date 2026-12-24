//! What schema v19 (the indexes of the input and of the stored state)
//! costs a database of 100,000 and 1,000,000 jobs: the time to migrate one
//! at schema 18 as the engine does at startup, its backup copy included,
//! and the bytes it adds. The links are about 200 bytes long, as a signed one is.

use std::path::{Path, PathBuf};
use std::time::Instant;

use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_store_sqlite::SqliteStore;
use bw_testkit::bench;
use rusqlite::Connection;
use tokio::runtime::Runtime;

mod support;

/// The database's size once compacted, in bytes.
fn compacted_size(path: &Path) -> u64 {
    let connection = Connection::open(path).expect("raw open");
    connection.execute_batch("VACUUM;").expect("vacuum");
    drop(connection);
    std::fs::metadata(path).expect("size").len()
}

/// Takes a database back to schema 18: v24, the torrents, goes first, then
/// v23, the removal journal, then v22, the completion order, then v21 and v20, whose plugin
/// tables v20 replaces again as it runs.
const TO_SCHEMA_18: &str = "
    DROP TABLE torrent_progress; DROP TABLE torrents;
    DELETE FROM refinery_schema_history WHERE version = 24;
    DROP TABLE removal_work; DELETE FROM refinery_schema_history WHERE version = 23;
    DROP INDEX jobs_complete_order; DROP INDEX jobs_complete_age;
    ALTER TABLE jobs DROP COLUMN completion_seq; ALTER TABLE jobs DROP COLUMN ages_from;
    ALTER TABLE jobs DROP COLUMN ageing_at;
    DELETE FROM refinery_schema_history WHERE version = 22;
    DELETE FROM settings WHERE key = 'history.completions';
    DELETE FROM refinery_schema_history WHERE version = 21;
    DELETE FROM refinery_schema_history WHERE version = 20;
    DROP INDEX jobs_by_input; DROP INDEX jobs_by_stored_state;
    DELETE FROM refinery_schema_history WHERE version = 19;";

/// Lengthens the job's link to about 200 bytes, as one with a signature is.
fn signed(mut job: JobRecord) -> JobRecord {
    let signature = format!(
        "{:0>140x}",
        u128::from(job.id.to_string().len() as u32) ^ 0xA5A5_5A5A
    );
    let link = format!("{}?signature={signature}", job.input);
    job.input = Locator::parse(&link).expect("URL");
    job
}

fn filled_at(runtime: &Runtime, jobs: u64) -> (tempfile::TempDir, PathBuf, u64) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bench.db");
    let store = SqliteStore::open(&path).expect("open");
    support::fill(&store, runtime, jobs, signed);
    drop(store);
    let connection = Connection::open(&path).expect("raw open");
    connection.execute_batch(TO_SCHEMA_18).expect("to schema 18");
    drop(connection);
    let before = compacted_size(&path);
    (dir, path, before)
}

fn measure_v19(runtime: &Runtime, jobs: u64) {
    let (_dir, path, before) = filled_at(runtime, jobs);
    let started = Instant::now();
    let store = SqliteStore::open(&path).expect("migrate");
    let took = started.elapsed();
    drop(store);
    let size = jobs / 1_000;
    bench::report(
        &format!("store/migrate_v19_{size}k"),
        took.as_secs_f64() * 1_000.0,
        "ms",
    );
    let both = compacted_size(&path);
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute_batch("DROP INDEX jobs_by_input;")
        .expect("drop");
    drop(connection);
    let state_only = compacted_size(&path);
    let bytes = |count: u64| f64::from(u32::try_from(count).expect("under 4 GB"));
    bench::report(&format!("store/v18_bytes_{size}k"), bytes(before), "bytes");
    bench::report(&format!("store/v19_bytes_{size}k"), bytes(both), "bytes");
    let input = both.saturating_sub(state_only);
    bench::report(
        &format!("store/v19_input_index_bytes_{size}k"),
        bytes(input),
        "bytes",
    );
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("runtime");
    measure_v19(&runtime, 100_000);
    measure_v19(&runtime, 1_000_000);
}
