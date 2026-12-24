//! The SQLite store and the memory fake page through the same jobs in the
//! same order, as jobs and as ids, and count the same total, for generated
//! jobs, filters, and orders: ids out of step with the time added, ties in
//! every field, every state with its details and steps, unknown sizes,
//! checksums in every status, jobs renamed, given checksums, and deleted
//! after they were added, and lists of ids with one of no job.

use crate::support;

use crate::support::Draw;
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::id_prefix::IdPrefix;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, JobState, PauseReason, State, StepIndex};
use bw_core::locator::Locator;
use bw_core::ports::{
    Direction, JobMatch, JobOrder, JobQuery, JobRecord, SizeRange, SortBy, StatePort, StateWrite, TimeRange,
};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::MemoryState;

const QUEUES: [QueueId; 2] = [QueueId::from_parts(1, 1), QueueId::from_parts(1, 2)];
const JOBS: u64 = 300;
const QUERIES: usize = 200;
const NAMES: [&str; 6] = ["Alpha", "alpha", "ÀLPHA", "beta", "Zeta", "été"];
const SIZES: [Option<u64>; 5] = [None, Some(0), Some(10), Some(10), Some(1 << 40)];
const CATEGORIES: [&str; 3] = ["other", "video", "music"];
const WORDS: [&str; 4] = ["alpha", "be", "example", "zzz"];
const JOB_STATES: [JobState; 10] = [
    JobState::Queued,
    JobState::Starting,
    JobState::Resolving,
    JobState::Active,
    JobState::Waiting,
    JobState::Verifying,
    JobState::PostProcessing,
    JobState::Complete,
    JobState::Failed,
    JobState::Paused,
];

fn state(draw: &mut Draw) -> State {
    let failed = |failed_step| {
        State::Failed(Failure {
            kind: JobErrorKind::Network,
            failed_step,
        })
    };
    let paused = |resume_step| State::Paused {
        reason: PauseReason::User,
        resume_step,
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
        failed(None),
        failed(Some(StepIndex(2))),
        paused(None),
        paused(Some(StepIndex(2))),
    ];
    *draw.pick(&states)
}

/// None, or one or two checksums: unverified, verified, mismatched, a
/// piece of the file, or of an algorithm no verifier computes.
fn checksums(draw: &mut Draw) -> Vec<Checksum> {
    (0..draw.below(3)).map(|_| checksum(draw)).collect()
}

fn checksum(draw: &mut Draw) -> Checksum {
    let unsupported = Algorithm::Other("crc32c".to_owned());
    let mut checksum = Checksum::from_text(&"ab".repeat(32), ChecksumOrigin::User).expect("SHA-256");
    match draw.below(5) {
        0 => {}
        1 => checksum.actual = Some(checksum.expected.clone()),
        2 => checksum.actual = Some(Digest::from_bytes(vec![0; 32])),
        3 => checksum.scope = ChecksumScope::Range(0..10),
        _ => {
            checksum = Checksum::whole_file(unsupported, "0a1b2c3d", ChecksumOrigin::User).expect("named");
        }
    }
    checksum.verified_at = checksum.actual.as_ref().map(|_| Timestamp(9));
    checksum
}

/// Renames, new checksums, and deletes of some of `jobs`, as a history
/// changes after jobs are added.
fn changes(draw: &mut Draw, jobs: &[JobRecord]) -> Vec<StateWrite> {
    let mut writes = Vec::new();
    for job in jobs {
        let write = match draw.below(8) {
            0 => StateWrite::DeleteJob(job.id),
            1 => {
                let mut renamed = job.clone();
                renamed.name = format!("{}.iso", draw.pick(&NAMES));
                StateWrite::put_job(renamed)
            }
            2 => StateWrite::PutChecksums {
                job: job.id,
                checksums: checksums(draw),
            },
            3 => {
                let mut changed = job.clone();
                changed.ignores_content_digest = !job.ignores_content_digest;
                changed.state = state(draw);
                StateWrite::put_job(changed)
            }
            4 => {
                let mut moved = job.clone();
                moved.position = place(draw);
                StateWrite::put_job(moved)
            }
            _ => continue,
        };
        writes.push(write);
    }
    writes
}

/// A place in the queues' order, with ties and some below zero.
fn place(draw: &mut Draw) -> i64 {
    i64::try_from(draw.below(20)).expect("small") - 5
}

fn generated(n: u64, draw: &mut Draw) -> JobRecord {
    let millis = u64::try_from(draw.below(1_000)).expect("small");
    let id = JobId::from_parts(millis, u128::from(n));
    let name = format!("{}.iso", draw.pick(&NAMES));
    let input = Locator::parse(&format!("https://example.com/{n}")).expect("URL");
    let mut job = JobRecord {
        name,
        input,
        ..support::job(id, *draw.pick(&QUEUES))
    };
    job.state = state(draw);
    job.total_bytes = *draw.pick(&SIZES);
    job.created_at = Timestamp(i64::try_from(draw.below(20)).expect("small"));
    job.position = place(draw);
    job.ignores_content_digest = draw.below(2) == 0;
    job.category = (*draw.pick(&CATEGORIES)).to_owned();
    job
}

fn bound<T: Copy>(draw: &mut Draw, values: &[T]) -> Option<T> {
    (draw.below(3) == 0).then(|| *draw.pick(values))
}

fn states(draw: &mut Draw) -> Vec<JobState> {
    let count = draw.below(3);
    (0..count).map(|_| *draw.pick(&JOB_STATES)).collect()
}

/// A few of `jobs`' ids and one of no job, a third of the time.
fn ids(draw: &mut Draw, jobs: &[JobRecord]) -> Vec<JobId> {
    if draw.below(3) != 0 {
        return Vec::new();
    }
    let mut ids: Vec<JobId> = (0..draw.below(60)).map(|_| draw.pick(jobs).id).collect();
    ids.push(JobId::from_parts(5_000, 1));
    ids
}

fn filter(draw: &mut Draw, jobs: &[JobRecord]) -> JobMatch {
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
        category: bound(draw, &["other", "video", "zzz"]).map(str::to_owned),
        ids: ids(draw, jobs),
        id_prefix: id_prefix(draw, jobs),
    }
}

/// The start of one of `jobs`' ids, a fifth of the time.
fn id_prefix(draw: &mut Draw, jobs: &[JobRecord]) -> Option<IdPrefix> {
    if draw.below(5) != 0 {
        return None;
    }
    let text = draw.pick(jobs).id.to_string();
    IdPrefix::parse(&text[..4 + draw.below(23)]).ok()
}

fn order(draw: &mut Draw) -> JobOrder {
    let bys = [
        SortBy::Id,
        SortBy::Added,
        SortBy::Name,
        SortBy::Size,
        SortBy::State,
        SortBy::Checksum,
        SortBy::Position,
    ];
    JobOrder {
        by: *draw.pick(&bys),
        direction: *draw.pick(&[Direction::Ascending, Direction::Descending]),
    }
}

/// Every page of `query`, each ending where the next starts; a store
/// whose keys disagree with the cursor's could page forever, so more
/// pages than jobs fail.
async fn pages(state: &dyn StatePort, mut query: JobQuery) -> Vec<Vec<JobId>> {
    let mut pages = Vec::new();
    loop {
        assert!(
            pages.len() <= usize::try_from(JOBS).expect("small"),
            "pages never end"
        );
        let page = state.find_jobs(&query).await.expect("find jobs");
        let Some(next) = page.next else {
            return pages;
        };
        query.after = Some(next);
        pages.push(page.jobs.iter().map(|job| job.id).collect());
    }
}

/// Every page of `query` as its ids and whether it carries a cursor,
/// each after the cursor the last one carries. Only the first page may
/// be empty.
async fn id_pages(state: &dyn StatePort, mut query: JobQuery) -> Vec<(Vec<JobId>, bool)> {
    let mut pages = Vec::new();
    loop {
        assert!(
            pages.len() <= usize::try_from(JOBS).expect("small"),
            "pages never end"
        );
        let page = state.list_job_ids(&query).await.expect("list job ids");
        let ids: Vec<JobId> = page.items.iter().map(|cursor| cursor.id).collect();
        assert!(
            pages.is_empty() || !ids.is_empty(),
            "page {} of {query:?} is empty",
            pages.len()
        );
        pages.push((ids, page.next.is_some()));
        let Some(next) = page.next else {
            return pages;
        };
        query.after = Some(next);
    }
}

/// The ids pages of both stores are the same, each with or without a
/// cursor alike, and hold the jobs `expected` lists.
async fn assert_ids_agree(
    sqlite: &dyn StatePort,
    memory: &dyn StatePort,
    query: &JobQuery,
    expected: &[Vec<JobId>],
) {
    let found = id_pages(sqlite, query.clone()).await;
    assert_eq!(found, id_pages(memory, query.clone()).await, "ids of {query:?}");
    let listed: Vec<Vec<JobId>> = found
        .into_iter()
        .map(|(ids, _)| ids)
        .filter(|ids| !ids.is_empty())
        .collect();
    assert_eq!(listed, expected, "ids of {query:?}");
}

#[tokio::test]
async fn sqlite_and_the_memory_fake_page_through_the_same_jobs_in_every_order() {
    let mut draw = Draw(0x2545_F491_4F6C_DD1D);
    let jobs: Vec<JobRecord> = (0..JOBS).map(|n| generated(n, &mut draw)).collect();
    let sqlite = SqliteStore::in_memory().expect("open");
    let memory = MemoryState::default();
    support::filled(&sqlite, &QUEUES, &jobs).await;
    support::filled(&memory, &QUEUES, &jobs).await;
    let mut writes: Vec<StateWrite> = jobs
        .iter()
        .map(|job| StateWrite::PutChecksums {
            job: job.id,
            checksums: checksums(&mut draw),
        })
        .collect();
    writes.extend(changes(&mut draw, &jobs));
    sqlite.commit(writes.clone()).await.expect("commit");
    memory.commit(writes).await.expect("commit");

    let mut found_any = 0;
    for _ in 0..QUERIES {
        let query = JobQuery {
            filter: filter(&mut draw, &jobs),
            order: order(&mut draw),
            after: None,
            limit: 1 + draw.below(40),
        };
        let expected = pages(&memory, query.clone()).await;
        assert_eq!(pages(&sqlite, query.clone()).await, expected, "{query:?}");
        assert_ids_agree(&sqlite, &memory, &query, &expected).await;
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
