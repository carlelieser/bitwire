//! The SQLite store and the memory fake page through the same jobs in the
//! same order, and count the same total, for generated jobs, filters, and
//! orders: ids out of step with the time added, ties in every field,
//! every state with its details, and unknown sizes.

mod support;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, JobState, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, SizeRange, SortBy, StatePort, TimeRange,
};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::MemoryState;
use support::Draw;

const QUEUES: [QueueId; 2] = [QueueId::from_parts(1, 1), QueueId::from_parts(1, 2)];
const JOBS: u64 = 300;
const QUERIES: usize = 200;
const NAMES: [&str; 6] = ["Alpha", "alpha", "ÀLPHA", "beta", "Zeta", "été"];
const SIZES: [Option<u64>; 5] = [None, Some(0), Some(10), Some(10), Some(1 << 40)];
const WORDS: [&str; 4] = ["alpha", "be", "example", "zzz"];
const JOB_STATES: [JobState; 5] = [
    JobState::Queued,
    JobState::Active,
    JobState::Complete,
    JobState::Failed,
    JobState::Paused,
];

fn state(draw: &mut Draw) -> State {
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    *draw.pick(&[State::Queued, State::Active, State::Complete, failed, paused])
}

fn generated(n: u64, draw: &mut Draw) -> JobRecord {
    let millis = u64::try_from(draw.below(1_000)).expect("small");
    let id = JobId::from_parts(millis, u128::from(n));
    let name = format!("{}.iso", draw.pick(&NAMES));
    let input = Locator::parse(&format!("https://example.com/{n}")).expect("URL");
    let mut job = support::job(id, *draw.pick(&QUEUES), name, input);
    job.state = state(draw);
    job.total_bytes = *draw.pick(&SIZES);
    job.created_at = Timestamp(i64::try_from(draw.below(20)).expect("small"));
    job
}

fn bound<T: Copy>(draw: &mut Draw, values: &[T]) -> Option<T> {
    (draw.below(3) == 0).then(|| *draw.pick(values))
}

fn states(draw: &mut Draw) -> Vec<JobState> {
    let count = draw.below(3);
    (0..count).map(|_| *draw.pick(&JOB_STATES)).collect()
}

fn filter(draw: &mut Draw) -> JobMatch {
    let times = [Timestamp(5), Timestamp(10), Timestamp(15)];
    JobMatch {
        text: bound(draw, &WORDS).map(|word| SearchText::parse(word).expect("query within limits")),
        states: states(draw),
        queue: bound(draw, &QUEUES),
        added: TimeRange {
            since: bound(draw, &times),
            before: bound(draw, &times),
        },
        size: SizeRange {
            min: bound(draw, &[0, 10, 11]),
            max: bound(draw, &[0, 10, 1 << 40]),
        },
    }
}

fn order(draw: &mut Draw) -> JobOrder {
    let bys = [
        SortBy::Id,
        SortBy::Added,
        SortBy::Name,
        SortBy::Size,
        SortBy::State,
    ];
    JobOrder {
        by: *draw.pick(&bys),
        direction: *draw.pick(&[Direction::Ascending, Direction::Descending]),
    }
}

/// Every page of `query`, each ending where the next starts.
async fn pages(state: &dyn StatePort, mut query: JobQuery) -> Vec<Vec<JobId>> {
    let mut pages = Vec::new();
    loop {
        let page = state.find_jobs(&query).await.expect("find jobs");
        let Some(last) = page.last() else {
            return pages;
        };
        query.after = Some(JobCursor::after(last, query.order.by));
        pages.push(page.iter().map(|job| job.id).collect());
    }
}

#[tokio::test]
async fn sqlite_and_the_memory_fake_page_through_the_same_jobs_in_every_order() {
    let mut draw = Draw(0x2545_F491_4F6C_DD1D);
    let jobs: Vec<JobRecord> = (0..JOBS).map(|n| generated(n, &mut draw)).collect();
    let sqlite = SqliteStore::in_memory().expect("open");
    let memory = MemoryState::default();
    support::filled(&sqlite, &QUEUES, &jobs).await;
    support::filled(&memory, &QUEUES, &jobs).await;

    let mut found_any = 0;
    for _ in 0..QUERIES {
        let query = JobQuery {
            filter: filter(&mut draw),
            order: order(&mut draw),
            after: None,
            limit: 1 + draw.below(40),
        };
        let expected = pages(&memory, query.clone()).await;
        assert_eq!(pages(&sqlite, query.clone()).await, expected, "{query:?}");
        let total = memory.count_jobs(&query.filter).await.expect("count");
        assert_eq!(
            sqlite.count_jobs(&query.filter).await.expect("count"),
            total,
            "{query:?}"
        );
        found_any += usize::from(!expected.is_empty());
    }

    assert!(found_any > QUERIES / 4, "only {found_any} queries found a job");
}
