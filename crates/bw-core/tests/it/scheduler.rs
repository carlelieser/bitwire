use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobPlacement, JobRecord, JobScheduling, JobSource, JobStatus, QueueRecord};
use bw_core::scheduler::admit;

const MAIN: QueueId = QueueId::from_parts(1, 1);
const NIGHT: QueueId = QueueId::from_parts(1, 2);

fn queue(id: QueueId, max_active: u16) -> QueueRecord {
    QueueRecord {
        id,
        name: format!("{id}"),
        max_active,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

fn job(n: u128, queue: QueueId, state: State) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: format!("job {n}"),
            ..JobRecord::queued(
                JobId::from_parts(2, n),
                queue,
                Locator::parse("https://example.com/file").expect("fixture URL"),
            )
            .source
        },
        status: JobStatus {
            state: state,
            ..JobRecord::queued(
                JobId::from_parts(2, n),
                queue,
                Locator::parse("https://example.com/file").expect("fixture URL"),
            )
            .status
        },
        scheduling: JobScheduling {
            position: i64::try_from(n).expect("small n"),
            ..JobRecord::queued(
                JobId::from_parts(2, n),
                queue,
                Locator::parse("https://example.com/file").expect("fixture URL"),
            )
            .scheduling
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(2, n),
                queue,
                Locator::parse("https://example.com/file").expect("fixture URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(2, n),
            queue,
            Locator::parse("https://example.com/file").expect("fixture URL"),
        )
    }
}

fn ids(jobs: &[&JobRecord]) -> Vec<JobId> {
    jobs.iter().map(|job| job.id).collect()
}

#[test]
fn the_first_queued_jobs_fill_the_free_slots() {
    let jobs = [
        job(1, MAIN, State::Active),
        job(2, MAIN, State::Queued),
        job(3, MAIN, State::Queued),
        job(4, MAIN, State::Queued),
    ];

    let admitted = admit(&[queue(MAIN, 3)], &jobs);

    assert_eq!(admitted, ids(&[&jobs[1], &jobs[2]]));
}

#[test]
fn waiting_jobs_keep_their_slot_and_paused_ones_do_not() {
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let jobs = [
        job(1, MAIN, State::Waiting),
        job(2, MAIN, paused),
        job(3, MAIN, State::Queued),
    ];

    assert_eq!(admit(&[queue(MAIN, 1)], &jobs), Vec::new());
    assert_eq!(admit(&[queue(MAIN, 2)], &jobs), ids(&[&jobs[2]]));
}

#[test]
fn queues_count_their_slots_apart() {
    let jobs = [
        job(1, MAIN, State::Active),
        job(2, MAIN, State::Queued),
        job(3, NIGHT, State::Queued),
    ];

    let admitted = admit(&[queue(MAIN, 1), queue(NIGHT, 1)], &jobs);

    assert_eq!(admitted, ids(&[&jobs[2]]));
}

#[test]
fn jobs_of_an_unknown_queue_never_start() {
    let jobs = [job(1, NIGHT, State::Queued)];

    assert_eq!(admit(&[queue(MAIN, 4)], &jobs), Vec::new());
}

#[test]
fn a_paused_queue_starts_none_of_its_jobs() {
    let paused = QueueRecord {
        is_paused: true,
        ..queue(QueueId::from_parts(1, 1), 3)
    };
    let open = queue(QueueId::from_parts(1, 2), 3);
    let held = job(1, paused.id, State::Queued);
    let started = job(2, open.id, State::Queued);

    assert_eq!(admit(&[paused, open], &[held, started.clone()]), ids(&[&started]));
}
