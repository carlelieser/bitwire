//! What the retention pass reads of the history (FEATURES F-3.4): only
//! `Complete` jobs with a place in the completion order, oldest first, cut
//! by when they started to age or by how many newer ones there are.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State, StepIndex};
use bw_core::ports::{Ageing, HistoryCut, HistoryEntry, JobRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;

use super::state::{commit, job, queue};

const AGED: QueueId = QueueId::from_parts(7, 1);

/// Runs the suite on a store holding no `Complete` job; it leaves none.
pub async fn run(state: &dyn StatePort) {
    let none = state.latest_ageing_start().await.expect("latest");
    assert_eq!(none, None, "no complete job ages");
    let jobs = seeded();
    let mut writes = vec![StateWrite::PutQueue(queue(AGED, "Aged"))];
    writes.extend(jobs.iter().cloned().map(StateWrite::put_job));
    commit(state, writes).await;
    let read = state.job(jobs[0].id).await.expect("read");
    assert_eq!(read.as_ref(), Some(&jobs[0]), "the order and the age read back");
    latest_ageing_start_is_of_complete_jobs(state).await;
    cut_by_age_is_strict_and_oldest_first(state, &jobs).await;
    cut_by_count_keeps_the_newest(state).await;
    counts_are_of_the_jobs_listed(state).await;
    let unaged = history(state, HistoryCut::Unaged).await;
    assert_eq!(unaged, vec![entry(&jobs, 704)], "the complete job not yet ageing");
    ageing_starts_a_batch_at_a_time(state).await;
    let highest = state.highest_completion().await.expect("highest");
    assert_eq!(highest, Some(28), "of any job, complete or not");
    let deletes = jobs.iter().map(|job| StateWrite::DeleteJob(job.id));
    commit(state, deletes.chain([StateWrite::DeleteQueue(AGED)]).collect()).await;
}

fn completed(n: u64, order: u64, ages_from: Option<i64>) -> JobRecord {
    let mut job = job(n, AGED, "aged.bin", "https://example.com/aged.bin");
    job.state = State::Complete;
    job.completed_at = Some(Timestamp(5_000_000 - i64::try_from(order).expect("small")));
    job.completion = Some(order);
    job.ages_from = ages_from.map(Timestamp);
    job.ageing_at = job.ages_from;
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
        State::Starting,
        State::Resolving,
        State::Active,
        State::Waiting,
        State::Verifying,
        State::PostProcessing { step: StepIndex(0) },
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

async fn history(state: &dyn StatePort, cut: HistoryCut) -> Vec<HistoryEntry> {
    state.history(cut).await.expect("history")
}

fn entry(jobs: &[JobRecord], n: u64) -> HistoryEntry {
    let id = JobId::from_parts(n, u128::from(n));
    let job = jobs.iter().find(|job| job.id == id).expect("seeded");
    HistoryEntry {
        job: job.id,
        completion: job.completion.expect("ordered"),
        ages_from: job.ages_from,
    }
}

async fn cut_by_age_is_strict_and_oldest_first(state: &dyn StatePort, jobs: &[JobRecord]) {
    let all = history(state, HistoryCut::AgedBefore(Timestamp(301))).await;
    let by_age = [705, 702, 703, 701].map(|n| entry(jobs, n));
    assert_eq!(all, by_age, "by age, then id");
    let some = history(state, HistoryCut::AgedBefore(Timestamp(200))).await;
    assert_eq!(
        some,
        vec![entry(jobs, 705)],
        "one that started to age at the cut is not before it"
    );
    assert!(
        history(state, HistoryCut::AgedBefore(Timestamp(100)))
            .await
            .is_empty()
    );
}

/// The latest believed time a complete job started to age at: of one
/// placed before the newest, not its later completion time, and not of a
/// failed job that ages later than any.
async fn latest_ageing_start_is_of_complete_jobs(state: &dyn StatePort) {
    let mut failed = completed(730, 50, Some(400));
    failed.state = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let earlier = completed(731, 2, Some(350));
    let mut ahead = completed(732, 3, Some(500));
    ahead.ageing_at = Some(Timestamp(320));
    let extra = [failed, earlier, ahead];
    commit(state, extra.iter().cloned().map(StateWrite::put_job).collect()).await;

    let latest = state.latest_ageing_start().await.expect("latest");

    assert_eq!(latest, Some(Timestamp(350)), "of 731, placed second");
    let deletes = extra.iter().map(|job| StateWrite::DeleteJob(job.id));
    commit(state, deletes.collect()).await;
}

async fn cut_by_count_keeps_the_newest(state: &dyn StatePort) {
    let order = async |count: u32| -> Vec<u64> {
        let entries = history(state, HistoryCut::BeyondNewest(count)).await;
        entries.iter().map(|entry| entry.completion).collect()
    };
    assert_eq!(
        order(2).await,
        vec![1, 4, 6],
        "oldest first, beyond the newest two"
    );
    assert_eq!(order(4).await, vec![1]);
    assert!(order(5).await.is_empty(), "as many as are complete");
    assert!(order(50).await.is_empty());
    assert_eq!(order(0).await, vec![1, 4, 6, 7, 9], "none kept");
}

async fn counts_are_of_the_jobs_listed(state: &dyn StatePort) {
    let cuts = [
        HistoryCut::AgedBefore(Timestamp(301)),
        HistoryCut::AgedBefore(Timestamp(200)),
        HistoryCut::AgedBefore(Timestamp(100)),
        HistoryCut::BeyondNewest(0),
        HistoryCut::BeyondNewest(2),
        HistoryCut::BeyondNewest(50),
        HistoryCut::Unaged,
    ];
    for cut in cuts {
        let listed = history(state, cut).await.len();
        let counted = state.count_history(cut).await.expect("count");
        assert_eq!(counted, u64::try_from(listed).expect("small"), "{cut:?}");
    }
}

/// Jobs not yet ageing: complete ones placed 30 to 32 and 40, and a
/// failed one placed 33.
fn unaged() -> Vec<JobRecord> {
    let mut failed = completed(723, 33, None);
    failed.state = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    vec![
        completed(720, 30, None),
        completed(721, 31, None),
        completed(722, 32, None),
        completed(724, 40, None),
        failed,
    ]
}

/// Starts the complete jobs not yet ageing and placed up to the place
/// given, two a write, each at the time given or its completion time where
/// that is later; the jobs of other states, already ageing, placed later,
/// or out of the order are left as they were.
async fn ageing_starts_a_batch_at_a_time(state: &dyn StatePort) {
    let extra = unaged();
    commit(state, extra.iter().cloned().map(StateWrite::put_job).collect()).await;
    // Between the completion times of 704 (4,999,993) and 720 (4,999,970).
    let at = Timestamp(4_999_980);
    let ageing = Ageing { at, through: 32 };

    let mut writes = Vec::new();
    for _ in 0..3 {
        writes.push(state.start_ageing(ageing, 2).await.expect("start ageing"));
    }

    assert_eq!(writes, [2, 2, 0], "two, then the last two, then none");
    let ages = async |n: u64| {
        let read = state
            .job(JobId::from_parts(n, u128::from(n)))
            .await
            .expect("read");
        let job = read.expect("stored");
        (job.ages_from, job.ageing_at)
    };
    assert_eq!(
        ages(704).await,
        (Some(Timestamp(4_999_993)), Some(at)),
        "its later completion, from the time believed"
    );
    assert_eq!(ages(720).await, (Some(at), Some(at)));
    assert_eq!(ages(722).await, (Some(at), Some(at)));
    assert_eq!(ages(723).await, (None, None), "a failed job does not age");
    assert_eq!(ages(724).await, (None, None), "placed after the place given");
    let already = Some(Timestamp(100));
    assert_eq!(ages(705).await, (already, already), "already ageing");
    let deletes = extra.iter().map(|job| StateWrite::DeleteJob(job.id));
    commit(state, deletes.collect()).await;
}
