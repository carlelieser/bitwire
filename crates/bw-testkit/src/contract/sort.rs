//! `StatePort::find_jobs` in each order: by the time added, the name in
//! any case and accent, the size with unknown below every known one, and
//! the state's name, ties by id, descending the exact reverse; pages
//! follow their cursor, and a cursor of another order is refused.

use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, SortBy, StateErrorKind, StatePort,
    StateWrite,
};
use bw_core::time::Timestamp;

use super::state::{commit, job, queue};

const SORTED: QueueId = QueueId::from_parts(8, 1);

/// Each order, ascending, as indices of [`sorted_jobs`].
const ORDERS: [(SortBy, [usize; 5]); 5] = [
    (SortBy::Id, [0, 1, 2, 3, 4]),
    (SortBy::Added, [2, 4, 0, 1, 3]),
    (SortBy::Name, [1, 2, 0, 4, 3]),
    (SortBy::Size, [1, 3, 0, 2, 4]),
    (SortBy::State, [3, 0, 4, 1, 2]),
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

fn sorted(n: u64, name: &str, total_bytes: Option<u64>, (added, state): (i64, State)) -> JobRecord {
    let mut sorted = job(n, SORTED, name, "https://example.com/sorted");
    sorted.total_bytes = total_bytes;
    sorted.created_at = Timestamp(added);
    sorted.state = state;
    sorted
}

/// Ties in every order: two names that fold alike, two sizes, two times
/// added, and two states.
fn sorted_jobs() -> Vec<JobRecord> {
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let mut beta = sorted(800, "beta.iso", Some(10), (5, State::Complete));
    beta.checksums = vec![Checksum::from_text(&"cd".repeat(32), ChecksumOrigin::User).expect("SHA-256")];
    vec![
        beta,
        sorted(801, "Alpha.iso", None, (5, failed)),
        sorted(802, "ÀLPHA.iso", Some(10), (3, State::Queued)),
        sorted(803, "zeta.iso", Some(0), (9, State::Active)),
        sorted(804, "Échelle.iso", Some(1 << 40), (3, State::Complete)),
    ]
}

async fn seed(state: &dyn StatePort) -> Vec<JobRecord> {
    let jobs = sorted_jobs();
    let mut writes = vec![StateWrite::PutQueue(queue(SORTED, "Sorted"))];
    writes.extend(jobs.iter().map(|job| StateWrite::put_job(job.clone())));
    writes.push(StateWrite::PutChecksums {
        job: jobs[0].id,
        checksums: jobs[0].checksums.clone(),
    });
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
        let page = state.find_jobs(&query).await.expect("find jobs");
        let Some(last) = page.last() else {
            return ids;
        };
        query.after = Some(JobCursor::after(last, order.by));
        ids.extend(page.iter().map(|job| job.id));
    }
}

async fn found_jobs_keep_their_checksums(state: &dyn StatePort, jobs: &[JobRecord]) {
    let order = JobOrder {
        by: SortBy::Name,
        direction: Direction::Descending,
    };
    let found = state.find_jobs(&in_queue(order, 100)).await.expect("find jobs");

    let beta = found.iter().find(|job| job.id == jobs[0].id).expect("beta");
    assert_eq!(beta.checksums, jobs[0].checksums);
    assert!(
        found
            .iter()
            .filter(|job| job.id != jobs[0].id)
            .all(|job| job.checksums.is_empty())
    );
}

async fn a_cursor_of_another_order_is_refused(state: &dyn StatePort, jobs: &[JobRecord]) {
    let by_size = JobOrder {
        by: SortBy::Size,
        direction: Direction::Ascending,
    };
    let query = JobQuery {
        after: Some(JobCursor::after(&jobs[0], SortBy::Name)),
        ..in_queue(by_size, 100)
    };

    let error = state
        .find_jobs(&query)
        .await
        .expect_err("a cursor of another order");
    assert_eq!(error.kind, StateErrorKind::InvalidQuery);
}
