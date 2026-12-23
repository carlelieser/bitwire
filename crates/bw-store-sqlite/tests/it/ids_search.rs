//! A list of ids beside a search keeps the named jobs the search matches,
//! in SQLite as in the memory fake, over more jobs with the word than a
//! search reads before it walks the order's index, so the store tests the
//! search on each named job rather than reading its matches.

use crate::support;

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, JobRecord, SortBy, StatePort};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::MemoryState;

const QUEUE: QueueId = QueueId::from_parts(1, 1);
/// Past the 2,000 matches a search reads before walking an order's index.
const JOBS: u64 = 2_500;

/// Every job but each tenth is named with `common`; each seventh is
/// unknown in size, and the time added runs against the id.
fn jobs() -> Vec<JobRecord> {
    (0..JOBS)
        .map(|n| {
            let mut job = support::job(JobId::from_parts(1, u128::from(n) + 1), QUEUE);
            job.name = match n % 10 {
                0 => format!("rare-{n}.iso"),
                _ => format!("common-{n}.iso"),
            };
            job.total_bytes = (n % 7 != 0).then_some(n % 13);
            job.created_at = Timestamp(i64::try_from(JOBS - n).expect("small") / 3);
            job
        })
        .collect()
}

/// Jobs that match the word and ones that do not, and an id of no job.
fn named(jobs: &[JobRecord]) -> Vec<JobId> {
    let mut ids: Vec<JobId> = jobs.iter().step_by(23).map(|job| job.id).collect();
    ids.push(JobId::from_parts(9, 9));
    ids
}

fn orders() -> Vec<JobOrder> {
    let bys = [
        SortBy::Id,
        SortBy::Added,
        SortBy::Name,
        SortBy::Size,
        SortBy::State,
    ];
    let directions = [Direction::Ascending, Direction::Descending];
    bys.iter()
        .flat_map(|&by| {
            directions
                .iter()
                .map(move |&direction| JobOrder { by, direction })
        })
        .collect()
}

async fn page_ids(state: &dyn StatePort, query: &JobQuery) -> (Vec<JobId>, Vec<JobId>) {
    let jobs = state.list_jobs(query).await.expect("list jobs").items;
    let ids = state.list_job_ids(query).await.expect("list job ids").items;
    (
        jobs.iter().map(|job| job.id).collect(),
        ids.iter().map(|cursor| cursor.id).collect(),
    )
}

#[tokio::test]
async fn a_list_of_ids_beside_a_common_word_keeps_the_named_jobs_it_matches() {
    let jobs = jobs();
    let sqlite = SqliteStore::in_memory().expect("open");
    let memory = MemoryState::default();
    support::filled(&sqlite, &[QUEUE], &jobs).await;
    support::filled(&memory, &[QUEUE], &jobs).await;
    let filter = JobMatch {
        text: Some(SearchText::parse("common").expect("query within limits")),
        ids: named(&jobs),
        ..JobMatch::default()
    };
    let total = memory.count_jobs(&filter).await.expect("count");
    assert!(total > 50, "only {total} named jobs match");
    assert!(total < 110, "{total} named jobs match: the word kept none out");

    assert_eq!(sqlite.count_jobs(&filter).await.expect("count"), total);
    for order in orders() {
        let query = JobQuery {
            filter: filter.clone(),
            order,
            after: None,
            limit: 1_000,
        };
        let (expected, _) = page_ids(&memory, &query).await;
        assert_eq!(u64::try_from(expected.len()).expect("small"), total);
        assert_eq!(
            page_ids(&sqlite, &query).await,
            (expected.clone(), expected),
            "{order:?}"
        );
    }
}
