//! A list of more ids than SQLite binds in one statement is read in
//! chunks inside the store: it keeps exactly the named jobs that exist, in
//! the order asked for, page after page, in SQLite as in the memory fake
//! (#471).

use crate::support;

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, JobRecord, SortBy, StatePort};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::MemoryState;

const QUEUE: QueueId = QueueId::from_parts(1, 1);
/// Past SQLite's limit of 32,766 variables in one statement.
const NAMED: u128 = 40_000;
/// Every this-th named id belongs to a job.
const EVERY: u128 = 67;
const PAGE: usize = 50;

fn id(n: u128) -> JobId {
    JobId::from_parts(1, n)
}

/// The jobs that exist, with names and times that run against their ids.
fn jobs() -> Vec<JobRecord> {
    (1..=NAMED / EVERY)
        .map(|n| {
            let mut job = support::job(id(n * EVERY), QUEUE);
            job.name = format!("file-{:03}.iso", (n * 7) % 101);
            job.total_bytes = (n % 5 != 0).then_some(u64::try_from(n % 11).expect("small"));
            job.created_at = Timestamp(i64::try_from(n % 13).expect("small"));
            job
        })
        .collect()
}

/// Every id up to `NAMED`, the ones of no job among them, shuffled so the
/// jobs' ids fall into every chunk, in no order.
fn named() -> Vec<JobId> {
    let mut ids: Vec<JobId> = (1..=NAMED).map(id).collect();
    ids.reverse();
    ids.rotate_left(12_345);
    ids
}

fn orders() -> Vec<JobOrder> {
    let bys = [SortBy::Id, SortBy::Name, SortBy::Size, SortBy::Added];
    let directions = [Direction::Ascending, Direction::Descending];
    bys.iter()
        .flat_map(|&by| {
            directions
                .iter()
                .map(move |&direction| JobOrder { by, direction })
        })
        .collect()
}

/// Every page of `query`, followed by its cursors: the ids of the jobs, and
/// of the ids alone.
async fn walked(state: &dyn StatePort, mut query: JobQuery) -> (Vec<JobId>, Vec<JobId>) {
    let (mut jobs, mut ids) = (Vec::new(), Vec::new());
    loop {
        let page = state.list_jobs(&query).await.expect("list jobs");
        jobs.extend(page.items.iter().map(|job| job.id));
        match page.next {
            Some(next) => query.after = Some(next),
            None => break,
        }
    }
    query.after = None;
    loop {
        let page = state.list_job_ids(&query).await.expect("list job ids");
        ids.extend(page.items.iter().map(|cursor| cursor.id));
        match page.next {
            Some(next) => query.after = Some(next),
            None => break,
        }
    }
    (jobs, ids)
}

#[tokio::test]
async fn more_ids_than_a_statement_binds_keep_exactly_the_jobs_that_exist() {
    let jobs = jobs();
    let sqlite = SqliteStore::in_memory().expect("open");
    let memory = MemoryState::default();
    support::filled(&sqlite, &[QUEUE], &jobs).await;
    support::filled(&memory, &[QUEUE], &jobs).await;
    let filter = JobMatch {
        ids: named(),
        ..JobMatch::default()
    };
    let existing = u64::try_from(jobs.len()).expect("small");

    assert_eq!(sqlite.count_jobs(&filter).await.expect("count"), existing);
    for order in orders() {
        let query = JobQuery {
            filter: filter.clone(),
            order,
            after: None,
            limit: PAGE,
        };
        let expected = walked(&memory, query.clone()).await;
        assert_eq!(expected.0.len(), jobs.len(), "{order:?}");
        let found = walked(&sqlite, query).await;
        assert_eq!(found.0, expected.0, "jobs, {order:?}");
        assert_eq!(found.1, expected.1, "ids, {order:?}");
    }
}

#[tokio::test]
async fn more_ids_than_a_statement_binds_read_a_job_named_twice_once() {
    let jobs = jobs();
    let sqlite = SqliteStore::in_memory().expect("open");
    support::filled(&sqlite, &[QUEUE], &jobs).await;
    let mut ids = named();
    ids.extend(named());
    let filter = JobMatch {
        ids,
        ..JobMatch::default()
    };
    let query = JobQuery {
        filter: filter.clone(),
        order: JobOrder::default(),
        after: None,
        limit: 1_000,
    };

    let page = sqlite.list_jobs(&query).await.expect("list");

    assert_eq!(page.items.len(), jobs.len());
    assert_eq!(
        sqlite.count_jobs(&filter).await.expect("count"),
        u64::try_from(jobs.len()).expect("small")
    );
}
