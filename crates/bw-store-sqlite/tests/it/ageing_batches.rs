//! The first trusted pass starts the history from before the upgrade
//! ageing set-wise, a bounded batch per write (FEATURES F-3.4): over 100k
//! such jobs, each write starts at most its batch, through the partial
//! index on the age, and leaves the jobs of other states alone.

use bw_core::ports::{Ageing, HistoryCut, StatePort};
use bw_core::time::Timestamp;
use bw_store_sqlite::{SqliteStore, history};
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

const ROWS: i64 = 100_000;
const FAILED: i64 = 10_000;
const BATCH: u32 = 10_000;
/// Half the jobs completed after it.
const AT: i64 = ROWS / 2;

fn raw(path: &std::path::Path) -> Connection {
    let connection = Connection::open(path).expect("raw open");
    for (name, arguments) in [("bw_search_words", 2), ("bw_sort_name", 1)] {
        connection
            .create_scalar_function(name, arguments, FunctionFlags::SQLITE_DETERMINISTIC, |_| {
                Ok(String::new())
            })
            .expect("function");
    }
    connection
}

/// `rows` complete jobs and `FAILED` failed ones, placed in the order and
/// not yet ageing, as an upgrade leaves them.
fn unaged_history(path: &std::path::Path, rows: i64) -> Connection {
    drop(SqliteStore::open(path).expect("open"));
    let mut connection = raw(path);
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
                "INSERT INTO jobs (id, queue_id, name, input, state, created_at, completed_at, completion_seq)
                 VALUES (?1, 'q', 'a.bin', 'https://example.com/a.bin', ?2, 0, ?3, ?3)",
            )
            .expect("insert");
        for n in 0..rows + FAILED {
            let state = if n < rows { "complete" } else { "failed:network" };
            insert.execute(params![format!("{n:08}"), state, n]).expect("job");
        }
    }
    transaction.commit().expect("commit");
    connection
}

fn count(connection: &Connection, sql: &str) -> i64 {
    connection.query_row(sql, [], |row| row.get(0)).expect("count")
}

#[tokio::test]
async fn a_hundred_thousand_jobs_start_ageing_a_batch_per_write() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let connection = unaged_history(&path, ROWS);
    let store = SqliteStore::open(&path).expect("open");

    let mut writes = Vec::new();
    loop {
        let ageing = Ageing {
            at: Timestamp(AT),
            through: u64::MAX,
        };
        let started = store.start_ageing(ageing, BATCH).await.expect("start");
        writes.push(started);
        if started < u64::from(BATCH) {
            break;
        }
    }

    let mut expected = vec![u64::from(BATCH); 10];
    expected.push(0);
    assert_eq!(writes, expected, "ten writes of a batch, and one that finds none");
    let unaged = store.count_history(HistoryCut::Unaged).await.expect("count");
    assert_eq!(unaged, 0);
    let off = count(
        &connection,
        &format!(
            "SELECT COUNT(*) FROM jobs WHERE state = 'complete' AND ages_from IS NOT MAX({AT}, completed_at)"
        ),
    );
    assert_eq!(
        off, 0,
        "each at the time given or its completion, whichever is later"
    );
    let others = count(&connection, "SELECT COUNT(*) FROM jobs WHERE ages_from IS NULL");
    assert_eq!(others, FAILED, "jobs in other states do not age");
}

#[test]
fn the_write_finds_its_jobs_through_the_age_index() {
    let dir = tempfile::tempdir().expect("temp dir");
    let connection = unaged_history(&dir.path().join("bitwire.db"), 1_000);

    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {}", history::START_AGEING))
        .expect("explain");
    let lines: Vec<String> = statement
        .query_map(params![AT, BATCH, ROWS], |row| row.get::<_, String>(3))
        .expect("plan")
        .map(|line| line.expect("line"))
        .collect();

    assert!(
        lines.iter().any(|line| line.contains("jobs_complete_age")),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.starts_with("SCAN jobs")),
        "{lines:?}"
    );
}
