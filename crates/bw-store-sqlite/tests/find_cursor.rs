//! A page's cursor carries the key the store sorted its last job at, so
//! pages follow on even where a stored name key differs from the engine's
//! fold, as after a change to `sort_name` that shipped without a refill.

mod support;

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, JobRecord, SortBy, StatePort};
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

const QUEUE: QueueId = QueueId::from_parts(1, 1);

fn named(n: u64, name: &str) -> JobRecord {
    JobRecord {
        name: name.to_owned(),
        ..support::job(JobId::from_parts(n, 1), QUEUE)
    }
}

#[tokio::test]
async fn pages_by_name_follow_the_stored_key_not_the_engines_fold() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let jobs = [named(1, "b.iso"), named(2, "c.iso")];
    support::filled(&store, &[QUEUE], &jobs).await;
    Connection::open(&path)
        .expect("raw open")
        .execute(
            "UPDATE jobs SET name_key = 'z' WHERE id = ?1",
            [jobs[0].id.to_string()],
        )
        .expect("stale key");
    let mut query = JobQuery {
        filter: JobMatch::default(),
        order: JobOrder {
            by: SortBy::Name,
            direction: Direction::Ascending,
        },
        after: None,
        limit: 1,
    };

    let mut listed = Vec::new();
    while listed.len() <= jobs.len() {
        let page = store.find_jobs(&query).await.expect("find");
        listed.extend(page.jobs.iter().map(|job| job.id));
        let Some(next) = page.next else {
            break;
        };
        query.after = Some(next);
    }

    assert_eq!(listed, [jobs[1].id, jobs[0].id]);
}
