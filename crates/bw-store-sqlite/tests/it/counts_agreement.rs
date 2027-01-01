use crate::support;

use crate::support::Draw;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State, StepIndex};
use bw_core::locator::Locator;
use bw_core::ports::{JobPlacement, JobRecord, JobStatus, StatePort, StateWrite};
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::MemoryState;

const QUEUES: [QueueId; 3] = [
    QueueId::from_parts(1, 1),
    QueueId::from_parts(1, 2),
    QueueId::from_parts(1, 3),
];
const JOBS: u64 = 400;
const LINKS: usize = 40;
const CATEGORIES: [&str; 4] = ["other", "video", "music", "removed_one"];

fn state(draw: &mut Draw) -> State {
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: Some(StepIndex(2)),
    };
    let states = [
        State::Queued,
        State::Starting,
        State::Resolving,
        State::Active,
        State::Waiting,
        State::Verifying,
        State::PostProcessing { step: StepIndex(1) },
        State::Complete,
        failed,
        paused,
    ];
    *draw.pick(&states)
}

fn link(n: usize) -> Locator {
    Locator::parse(&format!("https://example.com/{n}")).expect("URL")
}

fn generated(n: u64, draw: &mut Draw) -> JobRecord {
    let id = JobId::from_parts(draw.below(1_000) as u64, u128::from(n));
    let mut job = support::job(id, *draw.pick(&QUEUES));
    job.source.input = link(draw.below(LINKS));
    job.status.state = state(draw);
    job.placement.category = (*draw.pick(&CATEGORIES)).to_owned();
    job.scheduling.position = i64::try_from(draw.below(50)).expect("small");
    job
}

#[tokio::test]
async fn sqlite_and_the_memory_fake_count_and_look_up_the_same_jobs() {
    let mut draw = Draw(0x9E37_79B9_7F4A_7C15);
    let jobs: Vec<JobRecord> = (0..JOBS).map(|n| generated(n, &mut draw)).collect();
    let sqlite = SqliteStore::in_memory().expect("open");
    let memory = MemoryState::default();
    support::filled(&sqlite, &QUEUES, &jobs).await;
    support::filled(&memory, &QUEUES, &jobs).await;
    let changes: Vec<StateWrite> = jobs
        .iter()
        .filter_map(|job| match draw.below(4) {
            0 => Some(StateWrite::DeleteJob(job.id)),
            1 => Some(StateWrite::put_job(JobRecord {
                status: JobStatus {
                    state: state(&mut draw),
                    ..job.clone().status
                },
                placement: JobPlacement {
                    category: (*draw.pick(&CATEGORIES)).to_owned(),
                    ..job.clone().placement
                },
                ..job.clone()
            })),
            _ => None,
        })
        .collect();
    sqlite.commit(changes.clone()).await.expect("commit");
    memory.commit(changes).await.expect("commit");

    let counts = memory.job_counts().await.expect("counts");
    assert_eq!(sqlite.job_counts().await.expect("counts"), counts);
    assert!(counts.all > 100 && counts.states.len() > 5 && counts.categories.len() == CATEGORIES.len());
    for first in 0..LINKS {
        let links = [link(first), link((first + 7) % LINKS), link(LINKS + 1)];
        let found = memory.jobs_with_inputs(&links).await.expect("jobs with inputs");
        assert_eq!(
            sqlite.jobs_with_inputs(&links).await.expect("jobs with inputs"),
            found,
            "{links:?}"
        );
    }
}
