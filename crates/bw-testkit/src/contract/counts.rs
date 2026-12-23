//! `StatePort::job_counts` counts each state, queue, and category as
//! `count_jobs` counts the jobs of its filter, follows commits, and
//! `jobs_with_inputs` finds the jobs of the links it is given.

use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::QueueId;
use bw_core::job::{JobState, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobCounts, JobMatch, JobRecord, StatePort, StateWrite};

use super::state::{commit, job, queue};

const COUNTED: QueueId = QueueId::from_parts(9, 1);
const ASIDE: QueueId = QueueId::from_parts(9, 2);

/// Runs the suite; no other suite uses its queues or categories.
pub async fn run(state: &dyn StatePort) {
    counts_agree_with_counting_each_filter(state).await;
    counts_follow_commits(state).await;
    inputs_find_their_jobs_in_list_order(state).await;
}

fn counted(n: u64, queue: QueueId, category: &str, job_state: State) -> JobRecord {
    let mut record = job(n, queue, "counted", &format!("https://example.com/counted/{n}"));
    record.category = category.to_owned();
    record.state = job_state;
    record
}

fn paused() -> State {
    State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    }
}

fn seeded() -> Vec<JobRecord> {
    vec![
        counted(9_001, COUNTED, "counted_a", State::Queued),
        counted(9_002, COUNTED, "counted_a", State::Complete),
        counted(9_003, COUNTED, "counted_b", paused()),
        counted(9_004, ASIDE, "counted_a", paused()),
        counted(9_005, ASIDE, "counted_b", State::Active),
    ]
}

async fn counts(state: &dyn StatePort) -> JobCounts {
    state.job_counts().await.expect("job counts")
}

async fn counted_by(state: &dyn StatePort, filter: JobMatch) -> u64 {
    state.count_jobs(&filter).await.expect("count jobs")
}

async fn assert_counts_each_filter(state: &dyn StatePort, counts: &JobCounts) {
    assert_eq!(counts.all, counted_by(state, JobMatch::default()).await, "all");
    for (job_state, count) in &counts.states {
        let filter = JobMatch {
            states: vec![*job_state],
            ..JobMatch::default()
        };
        assert_eq!(*count, counted_by(state, filter).await, "{job_state:?}");
    }
    for (queue, count) in &counts.queues {
        let filter = JobMatch {
            queue: Some(*queue),
            ..JobMatch::default()
        };
        assert_eq!(*count, counted_by(state, filter).await, "queue {queue}");
    }
    for (category, count) in &counts.categories {
        let filter = JobMatch {
            category: Some(category.clone()),
            ..JobMatch::default()
        };
        assert_eq!(*count, counted_by(state, filter).await, "category {category}");
    }
    let by_rank: Vec<u8> = counts
        .states
        .iter()
        .map(|(job_state, _)| job_state.rank())
        .collect();
    assert!(by_rank.is_sorted(), "states in a job's life order: {by_rank:?}");
    let in_states: u64 = counts.states.iter().map(|(_, count)| count).sum();
    assert_eq!(in_states, counts.all, "a job is in one state");
}

fn of_state(counts: &JobCounts, wanted: JobState) -> u64 {
    let found = counts.states.iter().find(|(job_state, _)| *job_state == wanted);
    found.map_or(0, |(_, count)| *count)
}

async fn counts_agree_with_counting_each_filter(state: &dyn StatePort) {
    let before = counts(state).await;
    let mut writes = vec![
        StateWrite::PutQueue(queue(COUNTED, "Counted")),
        StateWrite::PutQueue(queue(ASIDE, "Counted aside")),
    ];
    writes.extend(seeded().into_iter().map(StateWrite::put_job));
    commit(state, writes).await;

    let after = counts(state).await;

    assert_counts_each_filter(state, &after).await;
    assert_eq!(after.all - before.all, 5);
    assert_eq!(after.queues[&COUNTED], 3);
    assert_eq!(after.queues[&ASIDE], 2);
    assert_eq!(after.categories["counted_a"], 3);
    assert_eq!(after.categories["counted_b"], 2);
    for (job_state, added) in [
        (JobState::Queued, 1),
        (JobState::Complete, 1),
        (JobState::Paused, 2),
        (JobState::Active, 1),
    ] {
        assert_eq!(
            of_state(&after, job_state) - of_state(&before, job_state),
            added,
            "{job_state:?}"
        );
    }
}

async fn counts_follow_commits(state: &dyn StatePort) {
    let before = counts(state).await;
    let mut finished = seeded()[0].clone();
    finished.state = State::Complete;
    finished.category = "counted_b".to_owned();
    commit(
        state,
        vec![
            StateWrite::put_job(finished),
            StateWrite::DeleteJob(seeded()[4].id),
        ],
    )
    .await;

    let after = counts(state).await;

    assert_counts_each_filter(state, &after).await;
    assert_eq!(before.all - after.all, 1, "a deleted job leaves every count");
    assert_eq!(
        of_state(&before, JobState::Queued) - of_state(&after, JobState::Queued),
        1
    );
    assert_eq!(
        of_state(&after, JobState::Complete) - of_state(&before, JobState::Complete),
        1
    );
    assert_eq!(before.categories["counted_a"] - after.categories["counted_a"], 1);
    assert_eq!(after.queues[&ASIDE], 1);
}

async fn inputs_find_their_jobs_in_list_order(state: &dyn StatePort) {
    let [early, late, other] = held_by_link(state).await;
    let link = |text: &str| Locator::parse(text).expect("contract URL");

    let both = state
        .jobs_with_inputs(&[link(SHARED)])
        .await
        .expect("jobs with inputs");
    let mixed = state
        .jobs_with_inputs(&[
            link("https://example.com/other"),
            link(SHARED),
            link("https://example.com/none"),
        ])
        .await
        .expect("jobs with inputs");
    let none = state.jobs_with_inputs(&[]).await.expect("jobs with inputs");

    assert_eq!(
        both,
        vec![early.clone(), late.clone()],
        "by position, with checksums"
    );
    assert_eq!(
        mixed,
        vec![early, late, other],
        "each link's jobs, none for a link no job has"
    );
    assert!(none.is_empty());
}

const SHARED: &str = "https://example.com/shared";

/// Two jobs of one link, the later added first, and a third of another;
/// returns them as the store reads them back.
async fn held_by_link(state: &dyn StatePort) -> [JobRecord; 3] {
    let mut late = job(9_012, COUNTED, "late", SHARED);
    late.position = 3;
    let mut early = job(9_011, ASIDE, "early", SHARED);
    early.position = 2;
    let other = job(9_013, COUNTED, "other", "https://example.com/other");
    let checksum = Checksum::from_text(&"ab".repeat(32), ChecksumOrigin::User).expect("SHA-256");
    let writes = vec![
        StateWrite::put_job(late.clone()),
        StateWrite::put_job(early.clone()),
        StateWrite::put_job(other.clone()),
        StateWrite::PutChecksums {
            job: early.id,
            checksums: vec![checksum.clone()],
        },
    ];
    commit(state, writes).await;
    early.checksums = vec![checksum];
    [early, late, other]
}
