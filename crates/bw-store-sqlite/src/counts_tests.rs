//! The plans of the counts and of the lookup by input over 100,000 jobs
//! on the bundled SQLite: each counts from a covering index, which reads
//! no job row, where a read of the table would say `SCAN jobs` alone.

use rusqlite::Connection;

use crate::SqliteStore;
use crate::counts::{BY_CATEGORY, BY_QUEUE, BY_STATE};
use crate::jobs::input_lookup;

const JOBS: u32 = 100_000;

fn filled(connection: &Connection) {
    connection
        .execute_batch(&format!(
            "INSERT INTO queues (id, name, max_active) VALUES ('q1', 'One', 3), ('q2', 'Two', 3);
             WITH RECURSIVE n(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM n WHERE x < {JOBS})
             INSERT INTO jobs (id, queue_id, name, input, state, created_at, total_bytes, category)
             SELECT printf('%026d', x), iif(x % 3 = 0, 'q1', 'q2'), 'job', 'https://example.com/' || x,
                 CASE x % 4 WHEN 0 THEN 'queued' WHEN 1 THEN 'complete' WHEN 2 THEN 'paused:user' ELSE 'active' END,
                 x, x, iif(x % 2 = 0, 'video', 'other')
             FROM n;"
        ))
        .expect("fill");
}

fn plan(connection: &Connection, sql: &str, values: &[&str]) -> Vec<String> {
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .expect("explain");
    let rows = statement
        .query_map(rusqlite::params_from_iter(values), |row| row.get::<_, String>(3))
        .expect("plan");
    rows.map(|row| row.expect("plan row")).collect()
}

#[test]
fn each_count_reads_a_covering_index_and_no_job_row_over_100k_jobs() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);

    for (sql, index) in [
        (BY_STATE, "jobs_by_stored_state"),
        (BY_QUEUE, "jobs_by_queue"),
        (BY_CATEGORY, "jobs_by_category"),
    ] {
        let expected = format!("SCAN jobs USING COVERING INDEX {index}");
        assert_eq!(plan(&connection, sql, &[]), [expected], "{sql}");
    }
}

#[test]
fn a_lookup_by_input_searches_its_index_and_without_it_scans_every_job() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    let values = ["https://example.com/7"];

    let indexed = plan(&connection, &input_lookup(), &values);
    connection.execute("DROP INDEX jobs_by_input", []).expect("drop");
    let unindexed = plan(&connection, &input_lookup(), &values);

    assert_eq!(indexed, ["SEARCH jobs USING INDEX jobs_by_input (input=?)"]);
    assert_eq!(unindexed, ["SCAN jobs"]);
}

#[test]
fn the_input_index_holds_the_input_alone() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");

    let mut statement = connection
        .prepare("SELECT name FROM pragma_index_info('jobs_by_input') ORDER BY seqno")
        .expect("index info");
    let columns: Vec<String> = statement
        .query_map([], |row| row.get(0))
        .expect("columns")
        .map(|column| column.expect("column"))
        .collect();

    assert_eq!(columns, ["input"], "a lookup sorts its few jobs itself");
}
