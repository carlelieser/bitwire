//! A stored name key can differ from the engine's fold, as after a change
//! to `sort_name` that shipped without a refill; pages must still follow
//! on.

use crate::support;

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, JobSource, SortBy, StatePort,
};
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

const QUEUE: QueueId = QueueId::from_parts(1, 1);

fn named(n: u64, name: &str) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: name.to_owned(),
            ..support::job(JobId::from_parts(n, 1), QUEUE).source
        },
        ..support::job(JobId::from_parts(n, 1), QUEUE)
    }
}

#[tokio::test]
async fn pages_by_name_follow_the_stored_key_not_the_engines_fold() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let jobs = [named(1, "b.iso"), named(2, "c.iso"), named(3, "d.iso")];
    support::filled(&store, &[QUEUE], &jobs).await;
    Connection::open(&path)
        .expect("raw open")
        .execute(
            "UPDATE jobs SET name_key = 'cz' WHERE id = ?1",
            [jobs[0].id.to_string()],
        )
        .expect("stale key");
    let query = JobQuery {
        filter: JobMatch::default(),
        order: JobOrder {
            by: SortBy::Name,
            direction: Direction::Ascending,
        },
        after: None,
        limit: 1,
    };

    let expected = [jobs[1].id, jobs[0].id, jobs[2].id];
    assert_eq!(found(&store, query.clone()).await, expected, "found");
    for is_ids in [false, true] {
        assert_eq!(
            listed(&store, query.clone(), is_ids).await,
            expected,
            "ids {is_ids}"
        );
    }
}

async fn found(store: &SqliteStore, mut query: JobQuery) -> Vec<JobId> {
    let mut found = Vec::new();
    while found.len() <= 3 {
        let page = store.find_jobs(&query).await.expect("find");
        found.extend(page.jobs.iter().map(|job| job.id));
        let Some(next) = page.next else {
            break;
        };
        query.after = Some(next);
    }
    found
}

async fn listed(store: &SqliteStore, mut query: JobQuery, is_ids: bool) -> Vec<JobId> {
    let mut listed = Vec::new();
    while listed.len() <= 3 {
        let (ids, next): (Vec<JobId>, Option<JobCursor>) = if is_ids {
            let page = store.list_job_ids(&query).await.expect("list job ids");
            (page.items.iter().map(|cursor| cursor.id).collect(), page.next)
        } else {
            let page = store.list_jobs(&query).await.expect("list jobs");
            (page.items.iter().map(|job| job.id).collect(), page.next)
        };
        listed.extend(ids);
        let Some(next) = next else {
            break;
        };
        query.after = Some(next);
    }
    listed
}
