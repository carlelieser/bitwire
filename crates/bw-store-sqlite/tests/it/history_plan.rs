use bw_store_sqlite::{SqliteStore, history};
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

const ROWS: i64 = 100_000;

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

fn assert_indexed(connection: &Connection, sql: &str) {
    let lines = plan(connection, sql);
    assert!(!lines.is_empty());
    assert!(
        !lines.iter().any(|line| line.contains("TEMP B-TREE")),
        "{lines:?}"
    );
    for line in &lines {
        if line.contains("jobs") {
            assert!(
                line.contains("USING INDEX") || line.contains("USING COVERING INDEX"),
                "{line:?} in {lines:?}"
            );
        }
    }
}

#[test]
fn the_pass_reads_complete_jobs_through_their_indexes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let connection = long_history(&dir.path().join("bitwire.db"));

    assert_indexed(&connection, history::AGED_BEFORE);
    assert_indexed(&connection, history::UNAGED);
    assert_indexed(&connection, history::BEYOND_NEWEST);
    assert_indexed(&connection, history::COUNT_AGED_BEFORE);
    assert_indexed(&connection, history::COUNT_UNAGED);
    assert_indexed(&connection, history::COUNT_BEYOND_NEWEST);
    assert_indexed(&connection, history::LATEST_AGEING_START);
}
