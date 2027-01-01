use bw_core::checksum::{Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, JobState, State};
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, SortBy, StateErrorKind, StatePort,
    StateWrite,
};
use bw_core::time::Timestamp;

use super::state::{commit, job, queue};

const SORTED: QueueId = QueueId::from_parts(8, 1);
const JOBS: usize = 5;

const ORDERS: [(SortBy, [usize; JOBS]); 7] = [
    (SortBy::Id, [0, 1, 2, 3, 4]),
    (SortBy::Added, [2, 4, 0, 1, 3]),
    (SortBy::Name, [1, 2, 0, 4, 3]),
    (SortBy::Size, [1, 3, 0, 2, 4]),
    (SortBy::State, [2, 3, 1, 0, 4]),
    (SortBy::Checksum, [3, 0, 4, 1, 2]),
    (SortBy::Position, [3, 1, 0, 4, 2]),
];

/// No other suite uses its queue.
pub async fn run(state: &dyn StatePort) {
    let jobs = seed(state).await;
    for (by, ascending) in ORDERS {
        let mut descending = ascending;
        descending.reverse();
        for (direction, expected) in [
            (Direction::Ascending, ascending),
            (Direction::Descending, descending),
        ] {
            let order = JobOrder { by, direction };
            let ids: Vec<JobId> = expected.iter().map(|&pick| jobs[pick].id).collect();
            assert_eq!(listed(state, order, 100).await, ids, "{order:?}");
            assert_eq!(listed(state, order, 2).await, ids, "{order:?} two at a time");
            assert_eq!(
                listed_ids(state, order, 2).await,
                ids,
                "ids {order:?} two at a time"
            );
            ids_carry_the_cursor_of_their_job(state, order).await;
        }
    }
    found_jobs_keep_their_checksums(state, &jobs).await;
    a_cursor_of_another_order_is_refused(state, &jobs).await;
    a_list_of_ids_keeps_only_those_jobs(state, &jobs).await;
    only_the_first_page_carries_its_total(state).await;
}

struct Sorted(u64, &'static str, Option<u64>);

impl Sorted {
    fn at(self, added: i64, state: State) -> JobRecord {
        let Self(n, name, total_bytes) = self;
        let mut sorted = job(n, SORTED, name, "https://example.com/sorted");
        sorted.content.total_bytes = total_bytes;
        sorted.status.created_at = Timestamp(added);
        sorted.status.state = state;
        sorted
    }
}

fn checksum(hex: &str) -> Checksum {
    Checksum::from_text(&hex.repeat(32), ChecksumOrigin::User).expect("SHA-256")
}

/// Ties in every order, so each must break them by id.
fn sorted_jobs() -> Vec<JobRecord> {
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let mut jobs = vec![
        Sorted(800, "beta.iso", Some(10)).at(5, State::Complete),
        Sorted(801, "Alpha.iso", None).at(5, failed),
        Sorted(802, "ÀLPHA.iso", Some(10)).at(3, State::Queued),
        Sorted(803, "zeta.iso", Some(0)).at(9, State::Active),
        Sorted(804, "Échelle.iso", Some(1 << 40)).at(3, State::Complete),
    ];
    for (job, position) in jobs.iter_mut().zip([7, 2, 9, -1, 7]) {
        job.scheduling.position = position;
    }
    jobs[0].content.checksums = vec![checksum("cd")];
    let mut piece = checksum("ab");
    piece.scope = ChecksumScope::Range(0..10);
    jobs[2].content.checksums = vec![piece];
    jobs[2].content.ignores_content_digest = true;
    let mut mismatch = checksum("ef");
    mismatch.actual = Digest::from_hex(&"00".repeat(32));
    mismatch.verified_at = Some(Timestamp(9));
    jobs[3].content.checksums = vec![checksum("cd"), mismatch];
    let mut verified = checksum("12");
    verified.actual = Some(verified.expected.clone());
    verified.verified_at = Some(Timestamp(9));
    jobs[4].content.checksums = vec![verified];
    jobs
}

async fn seed(state: &dyn StatePort) -> Vec<JobRecord> {
    let jobs = sorted_jobs();
    let mut writes = vec![StateWrite::PutQueue(queue(SORTED, "Sorted"))];
    writes.extend(jobs.iter().map(|job| StateWrite::put_job(job.clone())));
    writes.extend(jobs.iter().map(|job| StateWrite::PutChecksums {
        job: job.id,
        checksums: job.content.checksums.clone(),
    }));
    commit(state, writes).await;
    jobs
}

fn in_queue(order: JobOrder, limit: usize) -> JobQuery {
    JobQuery {
        filter: JobMatch {
            queue: Some(SORTED),
            ..JobMatch::default()
        },
        order,
        after: None,
        limit,
    }
}

async fn listed(state: &dyn StatePort, order: JobOrder, limit: usize) -> Vec<JobId> {
    let mut query = in_queue(order, limit);
    let mut ids = Vec::new();
    loop {
        assert!(ids.len() <= JOBS, "pages never end: {ids:?}");
        let page = state.find_jobs(&query).await.expect("find jobs");
        let Some(next) = page.next else {
            return ids;
        };
        query.after = Some(next);
        ids.extend(page.jobs.iter().map(|job| job.id));
    }
}

async fn listed_ids(state: &dyn StatePort, order: JobOrder, limit: usize) -> Vec<JobId> {
    let mut query = in_queue(order, limit);
    let mut ids = Vec::new();
    for _ in 0..JOBS.div_ceil(limit) {
        let page = state.list_job_ids(&query).await.expect("list job ids");
        assert!(page.items.len() <= limit, "{} past {limit}", page.items.len());
        ids.extend(page.items.iter().map(|cursor| cursor.id));
        query.after = page.next;
        assert_eq!(query.after.is_some(), ids.len() < JOBS, "{order:?} after {ids:?}");
        if query.after.is_some() {
            assert_eq!(query.after.as_ref(), page.items.last(), "{order:?}");
        }
    }
    ids
}

async fn ids_carry_the_cursor_of_their_job(state: &dyn StatePort, order: JobOrder) {
    let query = in_queue(order, 100);
    let found = state.find_jobs(&query).await.expect("find jobs");
    let expected: Vec<JobCursor> = found
        .jobs
        .iter()
        .map(|job| JobCursor::after(job, order))
        .collect();

    let cursors = state.list_job_ids(&query).await.expect("find job ids").items;
    assert_eq!(cursors, expected, "{order:?}");
}

async fn a_list_of_ids_keeps_only_those_jobs(state: &dyn StatePort, jobs: &[JobRecord]) {
    let by_name = JobOrder {
        by: SortBy::Name,
        direction: Direction::Ascending,
    };
    let unknown = JobId::from_parts(899, 1);
    let named = |ids: Vec<JobId>| JobMatch {
        ids,
        ..in_queue(by_name, 100).filter
    };
    let cases = [
        (
            named(vec![jobs[4].id, jobs[0].id, unknown]),
            vec![jobs[0].id, jobs[4].id],
        ),
        (named(vec![unknown]), Vec::new()),
        (
            JobMatch {
                states: vec![JobState::Complete],
                ..named(vec![jobs[0].id, jobs[3].id])
            },
            vec![jobs[0].id],
        ),
    ];
    for (filter, expected) in cases {
        let query = JobQuery {
            filter,
            ..in_queue(by_name, 100)
        };
        assert_lists(state, &query, &expected).await;
    }
}

async fn assert_lists(state: &dyn StatePort, query: &JobQuery, expected: &[JobId]) {
    let page = state.list_job_ids(query).await.expect("list job ids");
    let found: Vec<JobId> = page.items.iter().map(|cursor| cursor.id).collect();
    assert_eq!(found, expected, "{:?}", query.filter);
    assert_eq!(page.total, None, "total of {:?}", query.filter);
    let jobs = state.list_jobs(query).await.expect("list jobs");
    assert_eq!(jobs.total, None, "total of jobs of {:?}", query.filter);
}

async fn found_jobs_keep_their_checksums(state: &dyn StatePort, jobs: &[JobRecord]) {
    let order = JobOrder {
        by: SortBy::Name,
        direction: Direction::Descending,
    };
    let found = state
        .find_jobs(&in_queue(order, 100))
        .await
        .expect("find jobs")
        .jobs;

    for job in jobs {
        let read = found.iter().find(|read| read.id == job.id).expect("every job");
        assert_eq!(
            read.content.checksums, job.content.checksums,
            "{}",
            job.source.name
        );
    }
}

async fn a_cursor_of_another_order_is_refused(state: &dyn StatePort, jobs: &[JobRecord]) {
    let by = |by, direction| JobOrder { by, direction };
    let cases = [
        (
            by(SortBy::Name, Direction::Ascending),
            by(SortBy::Size, Direction::Ascending),
        ),
        (
            by(SortBy::Name, Direction::Ascending),
            by(SortBy::Name, Direction::Descending),
        ),
        (JobOrder::default(), by(SortBy::Id, Direction::Descending)),
    ];
    for (from, order) in cases {
        let query = JobQuery {
            after: Some(JobCursor::after(&jobs[0], from)),
            ..in_queue(order, 100)
        };
        let refusals = [
            ("find_jobs", state.find_jobs(&query).await.err()),
            ("list_jobs", state.list_jobs(&query).await.err()),
            ("list_job_ids", state.list_job_ids(&query).await.err()),
        ];
        for (call, error) in refusals {
            let kind = error.map(|error| error.kind);
            assert_eq!(
                kind,
                Some(StateErrorKind::InvalidQuery),
                "{call}, {from:?} for {order:?}"
            );
        }
    }
}

async fn only_the_first_page_carries_its_total(state: &dyn StatePort) {
    let by_name = JobOrder {
        by: SortBy::Name,
        direction: Direction::Ascending,
    };
    let first = in_queue(by_name, 2);
    let jobs = state.list_jobs(&first).await.expect("list jobs");
    let ids = state.list_job_ids(&first).await.expect("list job ids");
    let next = JobQuery {
        after: ids.items.last().cloned(),
        ..first.clone()
    };

    let total = Some(u64::try_from(JOBS).expect("small"));
    assert_eq!((jobs.items.len(), jobs.total), (2, total));
    assert_eq!((ids.items.len(), ids.total), (2, total));
    assert_eq!(jobs.next, ids.next, "a page of jobs and of ids end alike");
    assert_eq!(state.list_jobs(&next).await.expect("list jobs").total, None);
    assert_eq!(state.list_job_ids(&next).await.expect("list job ids").total, None);
}
