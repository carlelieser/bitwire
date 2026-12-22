//! What the retention pass reads of the history (FEATURES F-3.4): only
//! `Complete` jobs count, by their place in the completion order.

use bw_core::ids::QueueId;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;

use super::state::{commit, job, queue};

const AGED: QueueId = QueueId::from_parts(7, 1);

/// Runs the suite on a store holding no `Complete` job; it leaves none.
pub async fn run(state: &dyn StatePort) {
    assert_eq!(last(state).await, None, "no job has completed");
    let jobs = seeded();
    let mut writes = vec![StateWrite::PutQueue(queue(AGED, "Aged"))];
    writes.extend(jobs.iter().cloned().map(StateWrite::put_job));
    commit(state, writes).await;
    let read = state.job(jobs[0].id).await.expect("read");
    assert_eq!(read.as_ref(), Some(&jobs[0]), "the order and the age read back");
    assert_eq!(
        last(state).await,
        Some(9),
        "the latest place a complete job holds"
    );
    let deletes = jobs.iter().map(|job| StateWrite::DeleteJob(job.id));
    commit(state, deletes.chain([StateWrite::DeleteQueue(AGED)]).collect()).await;
}

fn completed(n: u64, order: u64, ages_from: Option<i64>) -> JobRecord {
    let mut job = job(n, AGED, "aged.bin", "https://example.com/aged.bin");
    job.state = State::Complete;
    job.completed_at = Some(Timestamp(5_000_000 - i64::try_from(order).expect("small")));
    job.completion = Some(order);
    job.ages_from = ages_from.map(Timestamp);
    job
}

/// Five complete jobs whose order and age disagree with their ids and
/// shown times, one without an age yet, one without an order, and jobs in
/// other states that once completed later.
fn seeded() -> Vec<JobRecord> {
    let mut jobs = vec![
        completed(705, 1, Some(100)),
        completed(701, 9, Some(300)),
        completed(703, 4, Some(200)),
        completed(702, 6, Some(200)),
        completed(704, 7, None),
    ];
    let mut unordered = completed(706, 0, Some(50));
    unordered.completion = None;
    jobs.push(unordered);
    let others = [
        State::Queued,
        State::Active,
        State::Failed(Failure {
            kind: JobErrorKind::Network,
            failed_step: None,
        }),
        State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        },
    ];
    for (index, other) in (0_u64..).zip(others) {
        let mut job = completed(710 + index, 20 + index, Some(10));
        job.state = other;
        jobs.push(job);
    }
    jobs
}

async fn last(state: &dyn StatePort) -> Option<u64> {
    state.last_completion().await.expect("last completion")
}
