//! Jobs stored before the completion order was kept take their place in it
//! by their completion time, then their id, and age from that time; one
//! without a completion time gets neither (FEATURES F-3.4).

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::StatePort;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use refinery::Target;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

mod embedded {
    refinery::embed_migrations!("migrations");
}

/// The schema just before the completion order.
const BEFORE_ORDER: i32 = 18;

/// Ids, states, and completion times as the schema before it stored them.
const STORED: [(u64, &str, Option<i64>); 5] = [
    (1, "complete", Some(300)),
    (2, "complete", Some(100)),
    (3, "failed:network", Some(200)),
    (4, "complete", None),
    (5, "complete", Some(100)),
];

fn id(n: u64) -> JobId {
    JobId::from_parts(n, 1)
}

fn before_completion_order(path: &std::path::Path) {
    let mut connection = Connection::open(path).expect("raw open");
    // The search and sort triggers call the store's functions; the words
    // and sort names do not matter here.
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
async fn jobs_stored_before_the_order_are_placed_by_completion_time_then_id() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    before_completion_order(&path);

    let store = SqliteStore::open(&path).expect("migrate");

    let mut placed = Vec::new();
    for (n, _, completed_at) in STORED {
        let job = store.job(id(n)).await.expect("read").expect("kept");
        assert_eq!(
            job.ages_from,
            completed_at.map(Timestamp),
            "job {n} ages from its time"
        );
        assert_eq!(
            job.completed_at,
            completed_at.map(Timestamp),
            "job {n} shows its time"
        );
        placed.push(job.completion);
    }
    assert_eq!(placed, [Some(4), Some(1), Some(3), None, Some(2)]);
    let last = store.setting("history.completions").await.expect("read");
    assert_eq!(last.as_deref(), Some("4"), "the last place handed out");
}
