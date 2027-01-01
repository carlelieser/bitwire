//! The stored order is used, never the completion time a wall clock wrote.

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{HistoryCut, StatePort};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use refinery::Target;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

mod embedded {
    refinery::embed_migrations!("migrations");
}

const BEFORE_ORDER: i32 = 21;

/// One completed under a clock that read 1970.
const STORED: [(u64, &str, Option<i64>); 5] = [
    (5, "complete", Some(1_700_000_300)),
    (2, "complete", Some(1_700_000_100)),
    (3, "failed:network", Some(1_700_000_200)),
    (1, "complete", Some(5)),
    (4, "complete", None),
];

fn id(n: u64) -> JobId {
    JobId::from_parts(n, 1)
}

fn before_completion_order(path: &std::path::Path) {
    let mut connection = Connection::open(path).expect("raw open");
    // What the search and sort triggers return does not matter here.
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
        .create_scalar_function("bw_sort_name", 1, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("sort name");
    embedded::migrations::runner()
        .set_target(Target::Version(BEFORE_ORDER))
        .run(&mut connection)
        .expect("the schema before the completion order");
    let queue = QueueId::from_parts(1, 1).to_string();
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [&queue],
        )
        .expect("queue");
    for (n, state, completed_at) in STORED {
        connection
            .execute(
                "INSERT INTO jobs (id, queue_id, name, input, state, created_at, completed_at)
                 VALUES (?1, ?2, 'a.bin', 'https://example.com/a.bin', ?3, 0, ?4)",
                params![id(n).to_string(), queue, state, completed_at],
            )
            .expect("job");
    }
}

#[tokio::test]
async fn jobs_stored_before_the_order_are_placed_as_stored_and_not_yet_ageing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    before_completion_order(&path);

    let store = SqliteStore::open(&path).expect("migrate");

    let mut placed = Vec::new();
    for (n, _, completed_at) in STORED {
        let job = store.job(id(n)).await.expect("read").expect("kept");
        assert_eq!(
            job.retention.ages_from, None,
            "job {n} starts ageing at the first trusted pass"
        );
        assert_eq!(job.retention.ageing_at, None, "job {n} has no believed ageing start");
        assert_eq!(
            job.status.completed_at,
            completed_at.map(Timestamp),
            "job {n} shows its time"
        );
        placed.push(job.retention.completion);
    }
    assert_eq!(placed, [Some(1), Some(2), None, Some(3), Some(4)]);
    let unaged = store.history(HistoryCut::Unaged).await.expect("history");
    let unaged: Vec<JobId> = unaged.iter().map(|entry| entry.job).collect();
    assert_eq!(unaged, [1, 2, 4, 5].map(id), "every complete job, by id");
    let last = store.setting("history.completions").await.expect("read");
    assert_eq!(last.as_deref(), Some("4"), "the last place handed out");
}
