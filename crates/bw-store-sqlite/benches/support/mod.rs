use bw_core::category::OTHER;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{
    JobContent, JobPlacement, JobRecord, JobScheduling, JobSource, JobStatus, QueueRecord, StatePort,
    StateWrite,
};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use tokio::runtime::Runtime;

pub const MAIN: QueueId = QueueId::from_parts(1, 1);
pub const RARE: QueueId = QueueId::from_parts(1, 2);
const WORDS: [&str; 10] = [
    "ubuntu", "debian", "fedora", "arch", "photos", "invoice", "backup", "movie", "music", "report",
];
const HOSTS: [&str; 7] = ["releases", "cdn", "mirror", "files", "media", "dl", "static"];
const STATES: [State; 4] = [State::Complete, State::Complete, State::Complete, State::Queued];
const PAUSED_AT_END: u64 = 50;
const BATCH: u64 = 1_000;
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

fn word(n: u64) -> &'static str {
    WORDS[usize::try_from(n % 10).expect("small")]
}

fn link(n: u64) -> Locator {
    let (host, word) = (HOSTS[usize::try_from(n % 7).expect("small")], word(n));
    Locator::parse(&format!("https://{host}.example.com/files/{word}/{n}.iso")).expect("URL")
}

fn is_rare(n: u64) -> bool {
    n.is_multiple_of(1_000)
}

pub fn job(n: u64, jobs: u64) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: format!("{}-{n}.iso", word(n)),
            ..JobRecord::queued(
                JobId::from_parts(n + 1, u128::from(n)),
                if is_rare(n) { RARE } else { MAIN },
                link(n),
            )
            .source
        },
        status: JobStatus {
            state: state(n, jobs),
            created_at: Timestamp(FIRST_ADDED + i64::try_from(n).expect("small") * 60),
            ..JobRecord::queued(
                JobId::from_parts(n + 1, u128::from(n)),
                if is_rare(n) { RARE } else { MAIN },
                link(n),
            )
            .status
        },
        content: JobContent {
            total_bytes: (!n.is_multiple_of(13)).then_some((n % 1_000) * 1_000_000),
            ..JobRecord::queued(
                JobId::from_parts(n + 1, u128::from(n)),
                if is_rare(n) { RARE } else { MAIN },
                link(n),
            )
            .content
        },
        scheduling: JobScheduling {
            position: i64::try_from(n).expect("small"),
            ..JobRecord::queued(
                JobId::from_parts(n + 1, u128::from(n)),
                if is_rare(n) { RARE } else { MAIN },
                link(n),
            )
            .scheduling
        },
        placement: JobPlacement {
            category: if is_rare(n) { RARE_CATEGORY } else { OTHER }.to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(n + 1, u128::from(n)),
                if is_rare(n) { RARE } else { MAIN },
                link(n),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(n + 1, u128::from(n)),
            if is_rare(n) { RARE } else { MAIN },
            link(n),
        )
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
