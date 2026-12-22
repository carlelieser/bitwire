//! History search and filters over 100,000 and 1,000,000 jobs on an
//! on-disk database (FEATURES F-3.4: under 100 ms over 100k rows). Each
//! lookup reads one `job.list` page of 101 jobs.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{JobState, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, QueueRecord, SizeRange, SortBy, StatePort,
    StateWrite, TimeRange,
};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::bench;
use tokio::runtime::Runtime;

const MAIN: QueueId = QueueId::from_parts(1, 1);
/// Holds one job in a thousand.
const RARE: QueueId = QueueId::from_parts(1, 2);
const WORDS: [&str; 10] = [
    "ubuntu", "debian", "fedora", "arch", "photos", "invoice", "backup", "movie", "music", "report",
];
const HOSTS: [&str; 7] = ["releases", "cdn", "mirror", "files", "media", "dl", "static"];
const STATES: [State; 4] = [State::Complete, State::Complete, State::Complete, State::Queued];
/// The newest jobs, the only ones paused.
const PAUSED_AT_END: u64 = 50;
const BATCH: u64 = 1_000;
const PAGE: usize = 101;
const FIRST_ADDED: i64 = 1_700_000_000;

fn state(n: u64, jobs: u64) -> State {
    if n >= jobs - PAUSED_AT_END {
        return State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        };
    }
    STATES[usize::try_from(n % 4).expect("small")]
}

fn job(n: u64, jobs: u64) -> JobRecord {
    let word = WORDS[usize::try_from(n % 10).expect("small")];
    let host = HOSTS[usize::try_from(n % 7).expect("small")];
    let url = format!("https://{host}.example.com/files/{word}/{n}.iso");
    JobRecord {
        id: JobId::from_parts(n + 1, u128::from(n)),
        queue: if n.is_multiple_of(1_000) { RARE } else { MAIN },
        name: format!("{word}-{n}.iso"),
        input: Locator::parse(&url).expect("URL"),
        state: state(n, jobs),
        directory: None,
        total_bytes: (!n.is_multiple_of(13)).then_some((n % 1_000) * 1_000_000),
        completed_bytes: 0,
        created_at: Timestamp(FIRST_ADDED + i64::try_from(n).expect("small") * 60),
        completed_at: None,
        error_message: None,
        error_detail: None,
        context_revision: 0,
        disk_full: None,
        mime: None,
        has_ranges: None,
        started_at: None,
        retry_at: None,
        elapsed_seconds: 0,
        position: i64::try_from(n).expect("small"),
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        download_limit: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
    }
}

fn queue(id: QueueId, name: &str) -> QueueRecord {
    QueueRecord {
        id,
        name: name.into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

fn fill(store: &SqliteStore, runtime: &Runtime, jobs: u64) {
    let queues = vec![
        StateWrite::PutQueue(queue(MAIN, "Main")),
        StateWrite::PutQueue(queue(RARE, "Rare")),
    ];
    runtime.block_on(store.commit(queues)).expect("queues");
    for start in (0..jobs).step_by(usize::try_from(BATCH).expect("small")) {
        let writes = (start..start + BATCH)
            .map(|n| StateWrite::put_job(job(n, jobs)))
            .collect();
        runtime.block_on(store.commit(writes)).expect("jobs");
    }
}

fn text(text: &str) -> JobMatch {
    JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        ..JobMatch::default()
    }
}

/// Complete jobs of at least 500 MB added in the newer half.
fn filtered(jobs: u64) -> JobMatch {
    let half_way = FIRST_ADDED + i64::try_from(jobs / 2).expect("small") * 60;
    JobMatch {
        states: vec![JobState::Complete],
        added: TimeRange {
            since: Some(Timestamp(half_way)),
            before: None,
        },
        size: SizeRange {
            min: Some(500_000_000),
            max: None,
        },
        ..JobMatch::default()
    }
}

/// The word every job has, queued, added in the newest hundredth.
fn every_word_narrowed(jobs: u64) -> JobMatch {
    let newest = FIRST_ADDED + i64::try_from(jobs - jobs / 100).expect("small") * 60;
    JobMatch {
        states: vec![JobState::Queued],
        added: TimeRange {
            since: Some(Timestamp(newest)),
            before: None,
        },
        ..text("example")
    }
}

fn first_page(filter: JobMatch) -> JobQuery {
    JobQuery {
        filter,
        order: JobOrder::default(),
        after: None,
        limit: PAGE,
    }
}

fn sorted(filter: JobMatch, by: SortBy, direction: Direction) -> JobQuery {
    JobQuery {
        order: JobOrder { by, direction },
        ..first_page(filter)
    }
}

/// The page that starts nine tenths of the way through the jobs.
fn deep(query: JobQuery, jobs: u64) -> JobQuery {
    let n = jobs - jobs / 10;
    JobQuery {
        after: Some(JobCursor::after(&job(n, jobs), query.order.by)),
        ..query
    }
}

fn sorts() -> Vec<(&'static str, SortBy, Direction)> {
    vec![
        ("added_newest", SortBy::Added, Direction::Descending),
        ("name", SortBy::Name, Direction::Ascending),
        ("size_largest", SortBy::Size, Direction::Descending),
        ("state", SortBy::State, Direction::Ascending),
    ]
}

fn lookups(jobs: u64) -> Vec<(&'static str, JobQuery)> {
    let rare = JobMatch {
        queue: Some(RARE),
        ..JobMatch::default()
    };
    let word_and_state = JobMatch {
        states: vec![JobState::Queued],
        ..text("photos")
    };
    let paused = JobMatch {
        states: vec![JobState::Paused],
        ..JobMatch::default()
    };
    vec![
        ("all", first_page(JobMatch::default())),
        ("word", first_page(text("ubuntu"))),
        ("two_words", first_page(text("mirror ubun"))),
        ("one_letter", first_page(text("u"))),
        ("one_job", first_page(text(&(jobs / 2).to_string()))),
        ("no_match", first_page(text("zzz"))),
        ("every_word", first_page(text("example"))),
        ("every_word_narrowed", first_page(every_word_narrowed(jobs))),
        ("filters", first_page(filtered(jobs))),
        ("rare_queue", first_page(rare)),
        ("rare_state_at_end", first_page(paused)),
        ("word_and_state", first_page(word_and_state)),
        ("deep_cursor", deep(first_page(JobMatch::default()), jobs)),
        ("every_word_deep_cursor", deep(first_page(text("example")), jobs)),
    ]
}

fn sorted_lookups(jobs: u64) -> Vec<(String, JobQuery)> {
    let paused = JobMatch {
        states: vec![JobState::Paused],
        ..JobMatch::default()
    };
    let mut lookups = Vec::new();
    for (name, by, direction) in sorts() {
        let all = sorted(JobMatch::default(), by, direction);
        lookups.push((format!("sort_{name}"), all.clone()));
        lookups.push((format!("sort_{name}_deep_cursor"), deep(all, jobs)));
        lookups.push((
            format!("sort_{name}_every_word"),
            sorted(text("example"), by, direction),
        ));
        lookups.push((format!("sort_{name}_word"), sorted(text("ubuntu"), by, direction)));
        lookups.push((
            format!("sort_{name}_rare_state"),
            sorted(paused.clone(), by, direction),
        ));
    }
    lookups
}

fn counts(jobs: u64) -> Vec<(&'static str, JobMatch)> {
    let paused = JobMatch {
        states: vec![JobState::Paused],
        ..JobMatch::default()
    };
    vec![
        ("all", JobMatch::default()),
        ("every_word", text("example")),
        ("word", text("ubuntu")),
        ("every_word_narrowed", every_word_narrowed(jobs)),
        ("filters", filtered(jobs)),
        ("rare_state", paused),
    ]
}

fn measure(runtime: &Runtime, jobs: u64, iterations: u32) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bench.db")).expect("open");
    fill(&store, runtime, jobs);
    let size = jobs / 1_000;
    let named = lookups(jobs)
        .into_iter()
        .map(|(name, query)| (name.to_owned(), query));
    for (name, query) in named.chain(sorted_lookups(jobs)) {
        bench::per_iteration(&format!("store/find_{name}_{size}k"), iterations, || {
            runtime.block_on(store.find_jobs(&query)).expect("find");
        });
    }
    for (name, filter) in counts(jobs) {
        bench::per_iteration(&format!("store/count_{name}_{size}k"), iterations, || {
            runtime.block_on(store.count_jobs(&filter)).expect("count");
        });
    }
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("runtime");
    measure(&runtime, 100_000, 10);
    measure(&runtime, 1_000_000, 2);
}
