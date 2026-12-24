//! The jobs the store benchmarks fill a database with: one in a thousand
//! in a rare queue, three in four complete, the newest paused, and a word
//! of ten in each name.

use bw_core::category::OTHER;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use tokio::runtime::Runtime;

pub const MAIN: QueueId = QueueId::from_parts(1, 1);
/// Holds one job in a thousand.
pub const RARE: QueueId = QueueId::from_parts(1, 2);
const WORDS: [&str; 10] = [
    "ubuntu", "debian", "fedora", "arch", "photos", "invoice", "backup", "movie", "music", "report",
];
const HOSTS: [&str; 7] = ["releases", "cdn", "mirror", "files", "media", "dl", "static"];
const STATES: [State; 4] = [State::Complete, State::Complete, State::Complete, State::Queued];
/// The newest jobs, the only ones paused.
const PAUSED_AT_END: u64 = 50;
const BATCH: u64 = 1_000;
/// The category of one job in a thousand; the rest are `other`.
pub const RARE_CATEGORY: &str = "rare";
pub const FIRST_ADDED: i64 = 1_700_000_000;

fn state(n: u64, jobs: u64) -> State {
    if n >= jobs - PAUSED_AT_END {
        return State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        };
    }
    STATES[usize::try_from(n % 4).expect("small")]
}

/// The word job `n`'s name and link are made of.
fn word(n: u64) -> &'static str {
    WORDS[usize::try_from(n % 10).expect("small")]
}

/// The link of job `n`.
fn link(n: u64) -> Locator {
    let (host, word) = (HOSTS[usize::try_from(n % 7).expect("small")], word(n));
    Locator::parse(&format!("https://{host}.example.com/files/{word}/{n}.iso")).expect("URL")
}

/// Whether job `n` is one of the few in the rare queue and category.
fn is_rare(n: u64) -> bool {
    n.is_multiple_of(1_000)
}

pub fn job(n: u64, jobs: u64) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(n + 1, u128::from(n)),
        queue: if is_rare(n) { RARE } else { MAIN },
        name: format!("{}-{n}.iso", word(n)),
        input: link(n),
        state: state(n, jobs),
        directory: None,
        total_bytes: (!n.is_multiple_of(13)).then_some((n % 1_000) * 1_000_000),
        completed_bytes: 0,
        created_at: Timestamp(FIRST_ADDED + i64::try_from(n).expect("small") * 60),
        completed_at: None,
        completion: None,
        ages_from: None,
        ageing_at: None,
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
        category: if is_rare(n) { RARE_CATEGORY } else { OTHER }.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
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

/// Fills `store` with `jobs` jobs, each shaped by `shape` first.
pub fn fill(store: &SqliteStore, runtime: &Runtime, jobs: u64, shape: impl Fn(JobRecord) -> JobRecord) {
    let queues = vec![
        StateWrite::PutQueue(queue(MAIN, "Main")),
        StateWrite::PutQueue(queue(RARE, "Rare")),
    ];
    runtime.block_on(store.commit(queues)).expect("queues");
    for start in (0..jobs).step_by(usize::try_from(BATCH).expect("small")) {
        let writes = (start..start + BATCH)
            .map(|n| StateWrite::put_job(shape(job(n, jobs))))
            .collect();
        runtime.block_on(store.commit(writes)).expect("jobs");
    }
}
