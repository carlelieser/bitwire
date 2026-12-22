//! Jobs stored before the completion order was kept take their place in it
//! by their completion time, then their id, and age from that time; one
//! without a completion time gets neither (FEATURES F-3.4).

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::StatePort;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use rusqlite::params;

mod support;

/// Ids, states, and completion times as schema 17 stored them.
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
    let connection = support::at_schema(path, 17);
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
    assert_eq!(store.last_completion().await.expect("last"), Some(4));
}
