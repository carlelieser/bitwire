//! `StatePort::find_jobs` in each order: by the time added, the name in
//! any case and accent, the size with unknown below every known one, the
//! state's rank in a job's life, and what the checksums found, ties by id,
//! descending the exact reverse; pages follow their cursor, and a cursor
//! of another sort or direction is refused.

use bw_core::checksum::{Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, SortBy, StateErrorKind, StatePort,
    StateWrite,
};
use bw_core::time::Timestamp;

use super::state::{commit, job, queue};

const SORTED: QueueId = QueueId::from_parts(8, 1);
/// The jobs [`seed`] puts in its queue.
const JOBS: usize = 5;

/// Each order, ascending, as indices of [`sorted_jobs`].
const ORDERS: [(SortBy, [usize; JOBS]); 6] = [
    (SortBy::Id, [0, 1, 2, 3, 4]),
    (SortBy::Added, [2, 4, 0, 1, 3]),
    (SortBy::Name, [1, 2, 0, 4, 3]),
    (SortBy::Size, [1, 3, 0, 2, 4]),
    (SortBy::State, [2, 3, 1, 0, 4]),
    (SortBy::Checksum, [3, 0, 4, 1, 2]),
];

/// Runs the suite; no other suite uses its queue.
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
        }
    }
    found_jobs_keep_their_checksums(state, &jobs).await;
    a_cursor_of_another_order_is_refused(state, &jobs).await;
}

/// A job of the sorted queue: `n`, its name, and its size, added at
/// `added` in `state`.
struct Sorted(u64, &'static str, Option<u64>);

impl Sorted {
    fn at(self, added: i64, state: State) -> JobRecord {
        let Self(n, name, total_bytes) = self;
        let mut sorted = job(n, SORTED, name, "https://example.com/sorted");
        sorted.total_bytes = total_bytes;
        sorted.created_at = Timestamp(added);
        sorted.state = state;
        sorted
    }
}

fn checksum(hex: &str) -> Checksum {
    Checksum::from_text(&hex.repeat(32), ChecksumOrigin::User).expect("SHA-256")
}

/// Ties in every order: two names that fold alike, two sizes, two times
/// added, two states, and two jobs without a checksum the list counts.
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
    jobs[0].checksums = vec![checksum("cd")];
    let mut piece = checksum("ab");
    piece.scope = ChecksumScope::Range(0..10);
    jobs[2].checksums = vec![piece];
    jobs[2].ignores_content_digest = true;
    let mut mismatch = checksum("ef");
    mismatch.actual = Digest::from_hex(&"00".repeat(32));
    mismatch.verified_at = Some(Timestamp(9));
    jobs[3].checksums = vec![checksum("cd"), mismatch];
    let mut verified = checksum("12");
    verified.actual = Some(verified.expected.clone());
    verified.verified_at = Some(Timestamp(9));
    jobs[4].checksums = vec![verified];
    jobs
}

async fn seed(state: &dyn StatePort) -> Vec<JobRecord> {
    let jobs = sorted_jobs();
    let mut writes = vec![StateWrite::PutQueue(queue(SORTED, "Sorted"))];
    writes.extend(jobs.iter().map(|job| StateWrite::put_job(job.clone())));
    writes.extend(jobs.iter().map(|job| StateWrite::PutChecksums {
        job: job.id,
        checksums: job.checksums.clone(),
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

/// Every job in the queue, `limit` at a time, each page after the last.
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
        assert_eq!(read.checksums, job.checksums, "{}", job.name);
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
        let error = state
            .find_jobs(&query)
            .await
            .expect_err("a cursor of another order");
        assert_eq!(error.kind, StateErrorKind::InvalidQuery, "{from:?} for {order:?}");
    }
}
