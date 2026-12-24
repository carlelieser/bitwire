//! The job log on disk: it outlives the store, existing jobs get their
//! start when the schema adds it, within the bound, `seq` never repeats,
//! and a purged job leaves none of it behind.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::log::{ENTRIES_KEPT, LogEntry, LogEvent};
use bw_core::ports::{JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

const QUEUE: QueueId = QueueId::from_parts(1, 1);
const JOB: JobId = JobId::from_parts(1, 2);
const SECRET: &str = "mirror-holiday-photos.example.net";

fn queue() -> QueueRecord {
    QueueRecord {
        id: QUEUE,
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

fn queued() -> JobRecord {
    JobRecord {
        id: JOB,
        queue: QUEUE,
        name: "file.bin".into(),
        input: Locator::parse("https://example.com/file.bin").expect("URL"),
        state: State::Queued,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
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
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        download_limit: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
        is_file_replaced: false,
        truncated: Vec::new(),
        conflict: Default::default(),
    }
}

fn redirected() -> StateWrite {
    StateWrite::AppendLog {
        job: JOB,
        entry: LogEntry {
            at: Timestamp(5),
            event: LogEvent::Redirected {
                to: format!("https://{SECRET}/file.bin"),
                is_truncated: false,
            },
        },
    }
}

async fn stored(store: &SqliteStore) {
    let writes = vec![
        StateWrite::PutQueue(queue()),
        StateWrite::put_job(queued()),
        redirected(),
    ];
    store.commit(writes).await.expect("commit");
}

#[tokio::test]
async fn the_log_survives_reopening() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    stored(&store).await;
    let before = store.job_log(JOB, None).await.expect("log");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");

    let after = reopened.job_log(JOB, None).await.expect("log");
    assert_eq!(after, before);
    assert_eq!(after.entries.len(), 1);
}

#[tokio::test]
async fn a_purged_job_leaves_no_log_in_the_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    stored(&store).await;

    let delete = vec![StateWrite::DeleteJob(JOB)];
    store.commit(delete).await.expect("delete");
    store.purge().await.expect("purge");

    let mut bytes = Vec::new();
    for entry in std::fs::read_dir(dir.path()).expect("read dir") {
        bytes.extend(std::fs::read(entry.expect("entry").path()).expect("read"));
    }
    let has_secret = bytes
        .windows(SECRET.len())
        .any(|window| window == SECRET.as_bytes());
    assert!(!has_secret, "the log's text stayed in the files");
}

/// The migrations up to schema 9.
const SCHEMA_NINE: [(&str, &str); 9] = [
    ("V1__initial", include_str!("../../migrations/V1__initial.sql")),
    (
        "V2__job_position",
        include_str!("../../migrations/V2__job_position.sql"),
    ),
    (
        "V3__job_error_message",
        include_str!("../../migrations/V3__job_error_message.sql"),
    ),
    (
        "V4__job_probe",
        include_str!("../../migrations/V4__job_probe.sql"),
    ),
    (
        "V5__job_elapsed",
        include_str!("../../migrations/V5__job_elapsed.sql"),
    ),
    (
        "V6__job_disk_full",
        include_str!("../../migrations/V6__job_disk_full.sql"),
    ),
    (
        "V7__job_retry_at",
        include_str!("../../migrations/V7__job_retry_at.sql"),
    ),
    (
        "V8__queue_position",
        include_str!("../../migrations/V8__queue_position.sql"),
    ),
    (
        "V9__job_checksums",
        include_str!("../../migrations/V9__job_checksums.sql"),
    ),
];

/// A database at schema 9 holding `count` queued jobs, `JOB` the oldest,
/// added at 77, the others one second apart after it.
fn schema_nine_with_jobs(path: &std::path::Path, count: u64) {
    let migrations: Vec<refinery::Migration> = SCHEMA_NINE
        .iter()
        .map(|(name, sql)| refinery::Migration::unapplied(name, sql).expect("migration"))
        .collect();
    let mut connection = Connection::open(path).expect("raw open");
    refinery::Runner::new(&migrations)
        .run(&mut connection)
        .expect("schema 9");
    let transaction = connection.transaction().expect("transaction");
    transaction
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [QUEUE.to_string()],
        )
        .expect("queue");
    for n in 0..count {
        transaction
            .execute(
                "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
                 VALUES (?1, ?2, 'a.bin', 'https://example.com/a.bin', 'queued', ?3)",
                rusqlite::params![
                    nth(n).to_string(),
                    QUEUE.to_string(),
                    77 + i64::try_from(n).expect("few")
                ],
            )
            .expect("job");
    }
    transaction.commit().expect("commit");
}

/// `JOB`, then jobs after it.
fn nth(n: u64) -> JobId {
    JobId::from_parts(1, 2 + u128::from(n))
}

#[tokio::test]
async fn a_job_from_before_the_log_starts_its_log_when_it_was_added() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    schema_nine_with_jobs(&path, 1);

    let store = SqliteStore::open(&path).expect("migrate");

    let log = store.job_log(JOB, None).await.expect("log");
    let entries: Vec<_> = log.entries.into_iter().map(|logged| logged.entry).collect();
    let added = LogEntry {
        at: Timestamp(77),
        event: LogEvent::Added,
    };
    assert_eq!(entries, vec![added]);
    assert!(!log.has_earlier);
    store.commit(vec![redirected()]).await.expect("append");
}

#[tokio::test]
async fn migrating_more_jobs_than_the_log_keeps_starts_only_the_newest() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    schema_nine_with_jobs(&path, ENTRIES_KEPT + 1);

    let store = SqliteStore::open(&path).expect("migrate");

    let oldest = store.job_log(JOB, None).await.expect("log");
    assert_eq!(
        oldest.entries,
        Vec::new(),
        "the oldest job got an entry past the bound"
    );
    let second = store.job_log(nth(1), None).await.expect("log");
    assert_eq!(second.entries.len(), 1);
    let newest = nth(ENTRIES_KEPT);
    let append = StateWrite::AppendLog {
        job: newest,
        entry: LogEntry {
            at: Timestamp(1),
            event: LogEvent::Started,
        },
    };
    store.commit(vec![append]).await.expect("append");
    let second = store.job_log(nth(1), None).await.expect("log");
    assert_eq!(second.entries, Vec::new(), "the migrated rows were not counted");
}

#[tokio::test]
async fn seq_keeps_growing_after_the_newest_entry_goes_and_the_store_reopens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    stored(&store).await;
    let gone = store.job_log(JOB, None).await.expect("log").entries[0].seq;
    store
        .commit(vec![StateWrite::DeleteJob(JOB)])
        .await
        .expect("delete");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");
    stored(&reopened).await;

    let seq = reopened.job_log(JOB, None).await.expect("log").entries[0].seq;
    assert!(seq > gone, "seq {seq} reused after {gone}");
}

#[tokio::test]
async fn counts_that_drifted_are_counted_again_as_the_store_opens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    stored(&store).await;
    drop(store);
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute_batch("UPDATE event_counts SET rows = rows + 20000")
        .expect("drift");
    drop(connection);

    let reopened = SqliteStore::open(&path).expect("reopen");
    reopened.commit(vec![redirected()]).await.expect("append");

    let log = reopened.job_log(JOB, None).await.expect("log");
    assert_eq!(log.entries.len(), 2, "the drifted count dropped entries");
}
