//! The retention pass's queries are served by the partial indexes on
//! complete jobs, and the rebuild of a lost `history.highest` reads only
//! complete jobs, in a history of 100k rows (FEATURES F-3.4): no query
//! scans the table or sorts outside an index.

use bw_store_sqlite::{SqliteStore, history};
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

const ROWS: i64 = 100_000;

/// A store of `ROWS` jobs, a tenth of them failed, the rest complete and
/// in the order they aged.
fn long_history(path: &std::path::Path) -> Connection {
    drop(SqliteStore::open(path).expect("open"));
    let mut connection = Connection::open(path).expect("raw open");
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_DETERMINISTIC, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
        .create_scalar_function("bw_sort_name", 1, FunctionFlags::SQLITE_DETERMINISTIC, |_| {
            Ok(String::new())
        })
        .expect("sort name");
    let transaction = connection.transaction().expect("transaction");
    transaction
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES ('q', 'Main', 3)",
            [],
        )
        .expect("queue");
    {
        let mut insert = transaction
            .prepare(
                "INSERT INTO jobs (id, queue_id, name, input, state, created_at, completed_at, completion_seq, ages_from, ageing_at)
                 VALUES (?1, 'q', 'a.bin', 'https://example.com/a.bin', ?2, 0, ?3, ?3, ?3, ?3)",
            )
            .expect("insert");
        for n in 0..ROWS {
            let state = if n % 10 == 0 { "failed:network" } else { "complete" };
            insert.execute(params![format!("{n:08}"), state, n]).expect("job");
        }
    }
    transaction.commit().expect("commit");
    connection
}

/// The plan's lines, as `EXPLAIN QUERY PLAN` gives them.
fn plan(connection: &Connection, sql: &str) -> Vec<String> {
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .expect("explain");
    let count = statement.parameter_count();
    let bound = vec![50_000_i64; count];
    let rows = statement
        .query_map(rusqlite::params_from_iter(bound), |row| row.get::<_, String>(3))
        .expect("plan");
    rows.map(|row| row.expect("line")).collect()
}

fn assert_served_by(connection: &Connection, sql: &str, index: &str) {
    let lines = plan(connection, sql);
    let reads = lines.iter().filter(|line| line.contains("jobs"));
    for line in reads {
        assert!(line.contains(index), "{line:?} in {lines:?}");
    }
    assert!(
        !lines.iter().any(|line| line.contains("TEMP B-TREE")),
        "{lines:?}"
    );
    assert!(!lines.is_empty());
}

#[test]
fn the_pass_reads_complete_jobs_through_their_indexes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let connection = long_history(&dir.path().join("bitwire.db"));

    assert_served_by(&connection, history::AGED_BEFORE, "jobs_complete_age");
    assert_served_by(&connection, history::UNAGED, "jobs_complete_age");
    assert_served_by(&connection, history::BEYOND_NEWEST, "jobs_complete_order");
    assert_served_by(&connection, history::COUNT_AGED_BEFORE, "jobs_complete_age");
    assert_served_by(&connection, history::COUNT_UNAGED, "jobs_complete_age");
    assert_served_by(&connection, history::COUNT_BEYOND_NEWEST, "jobs_complete_order");
    // No index of its own: a scan of the complete jobs, and no other row.
    assert_served_by(&connection, history::LATEST_AGEING_START, "jobs_by_stored_state");
}
