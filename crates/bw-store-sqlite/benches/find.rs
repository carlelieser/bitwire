//! History search and filters over 10,000 and 100,000 jobs on an on-disk
//! database (FEATURES F-3.4: under 100 ms over 100k rows). Each lookup
//! reads one `job.list` page of 101 jobs.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{JobState, State};
use bw_core::locator::Locator;
use bw_core::ports::{
    JobMatch, JobQuery, JobRecord, QueueRecord, SizeRange, StatePort, StateWrite, TimeRange,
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
const BATCH: u64 = 1_000;
const PAGE: usize = 101;
const FIRST_ADDED: i64 = 1_700_000_000;

fn job(n: u64) -> JobRecord {
    let word = WORDS[usize::try_from(n % 10).expect("small")];
    let host = HOSTS[usize::try_from(n % 7).expect("small")];
    let url = format!("https://{host}.example.com/files/{word}/{n}.iso");
    JobRecord {
        id: JobId::from_parts(n + 1, u128::from(n)),
        queue: if n.is_multiple_of(1_000) { RARE } else { MAIN },
        name: format!("{word}-{n}.iso"),
        input: Locator::parse(&url).expect("URL"),
        state: STATES[usize::try_from(n % 4).expect("small")],
        directory: None,
        total_bytes: (!n.is_multiple_of(13)).then_some((n % 1_000) * 1_000_000),
        completed_bytes: 0,
        created_at: Timestamp(FIRST_ADDED + i64::try_from(n).expect("small") * 60),
        completed_at: None,
        completion: None,
        ages_from: None,
        error_message: None,
        error_detail: None,
        error_challenge: None,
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
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        is_file_replaced: false,
        conflict: Default::default(),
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
            .map(|n| StateWrite::put_job(job(n)))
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

fn lookups(jobs: u64) -> Vec<(&'static str, JobMatch)> {
    let rare = JobMatch {
        queue: Some(RARE),
        ..JobMatch::default()
    };
    let word_and_state = JobMatch {
        states: vec![JobState::Queued],
        ..text("photos")
    };
    vec![
        ("all", JobMatch::default()),
        ("word", text("ubuntu")),
        ("two_words", text("mirror ubun")),
        ("one_letter", text("u")),
        ("one_job", text(&(jobs / 2).to_string())),
        ("no_match", text("zzz")),
        ("filters", filtered(jobs)),
        ("rare_queue", rare),
        ("word_and_state", word_and_state),
    ]
}

fn measure(runtime: &Runtime, jobs: u64) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bench.db")).expect("open");
    fill(&store, runtime, jobs);
    for (name, filter) in lookups(jobs) {
        let query = JobQuery {
            filter,
            after: None,
            limit: PAGE,
        };
        bench::per_iteration(&format!("store/find_{name}_{}k", jobs / 1_000), 20, || {
            runtime.block_on(store.find_jobs(&query)).expect("find");
        });
    }
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("runtime");
    measure(&runtime, 10_000);
    measure(&runtime, 100_000);
}
