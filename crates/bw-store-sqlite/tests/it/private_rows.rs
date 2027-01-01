use std::path::Path;

use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{
    Checkpoint, JobPlacement, JobRecord, JobSource, JobStatus, QueueRecord, StatePort, StateWrite,
};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use refinery::Target;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OptionalExtension};

mod embedded {
    refinery::embed_migrations!("migrations");
}

const BEFORE_PRIVATE: i32 = 30;
const SCRUB_OWED: &str = "credentials.scrub_owed";
/// Each starts with a letter of its own: the index stores a word after the
/// shared start of the word before it, which would hide it from a scan.
const SENTINELS: [&str; 4] = ["zebraname", "yakhost", "walruspath", "vulturequery"];

fn job(n: u64, is_private: bool) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: "zebraname.iso".to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(n, u128::from(n)),
                QueueId::from_parts(1, 1),
                Locator::parse("https://yakhost.example/walruspath?vulturequery").expect("URL"),
            )
            .source
        },
        status: JobStatus {
            created_at: Timestamp(1),
            ..JobRecord::queued(
                JobId::from_parts(n, u128::from(n)),
                QueueId::from_parts(1, 1),
                Locator::parse("https://yakhost.example/walruspath?vulturequery").expect("URL"),
            )
            .status
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            is_private_download: is_private,
            ..JobRecord::queued(
                JobId::from_parts(n, u128::from(n)),
                QueueId::from_parts(1, 1),
                Locator::parse("https://yakhost.example/walruspath?vulturequery").expect("URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(n, u128::from(n)),
            QueueId::from_parts(1, 1),
            Locator::parse("https://yakhost.example/walruspath?vulturequery").expect("URL"),
        )
    }
}

fn queue() -> QueueRecord {
    QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        download_limit: None,
        position: 0,
    }
}

fn wal_len(dir: &Path) -> u64 {
    std::fs::metadata(dir.join("bitwire.db-wal")).map_or(0, |meta| meta.len())
}

fn held(dir: &Path) -> Vec<&'static str> {
    let files: Vec<Vec<u8>> = std::fs::read_dir(dir)
        .expect("read dir")
        .map(|entry| std::fs::read(entry.expect("entry").path()).expect("read"))
        .collect();
    let holds = |word: &str| {
        let has = |bytes: &Vec<u8>| bytes.windows(word.len()).any(|window| window == word.as_bytes());
        files.iter().any(has)
    };
    SENTINELS.into_iter().filter(|word| holds(word)).collect()
}

async fn stored(dir: &Path, job: &JobRecord) -> SqliteStore {
    let store = SqliteStore::open(&dir.join("bitwire.db")).expect("open");
    let writes = vec![StateWrite::PutQueue(queue()), StateWrite::put_job(job.clone())];
    store.commit(writes).await.expect("store");
    store
}

async fn stored_then_deleted(dir: &Path, job: JobRecord) -> SqliteStore {
    let store = stored(dir, &job).await;
    store
        .commit(vec![StateWrite::DeleteJob(job.id)])
        .await
        .expect("delete");
    store
}

#[tokio::test]
async fn deleting_a_public_job_without_a_context_leaves_the_wal_to_the_idle_checkpoint() {
    let dir = tempfile::tempdir().expect("temp dir");

    let store = stored_then_deleted(dir.path(), job(1, false)).await;

    assert!(wal_len(dir.path()) > 0, "the WAL was emptied");
    drop(store);
}

#[tokio::test]
async fn deleting_a_private_job_without_a_context_leaves_no_trace_on_disk() {
    let dir = tempfile::tempdir().expect("temp dir");
    let private = job(1, true);
    let store = stored(dir.path(), &private).await;
    assert_eq!(held(dir.path()), SENTINELS, "the job was written");

    let committed = store
        .commit(vec![StateWrite::DeleteJob(private.id)])
        .await
        .expect("delete");

    assert_eq!(committed.checkpoint, Checkpoint::Done);
    assert_eq!(wal_len(dir.path()), 0, "the WAL still holds frames");
    assert_eq!(
        held(dir.path()),
        Vec::<&str>::new(),
        "the deleted job is still on disk"
    );
    drop(store);
}

#[tokio::test]
async fn a_delete_a_reader_holds_back_leaves_the_scrub_owed_until_a_later_checkpoint() {
    let dir = tempfile::tempdir().expect("temp dir");
    let private = job(1, true);
    let store = stored(dir.path(), &private).await;
    let reader = Connection::open(dir.path().join("bitwire.db")).expect("reader");
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM jobs;")
        .expect("a read held open");
    let committed = store
        .commit(vec![StateWrite::DeleteJob(private.id)])
        .await
        .expect("delete");
    assert_eq!(committed.checkpoint, Checkpoint::Busy);
    assert_eq!(
        store.setting(SCRUB_OWED).await.expect("read"),
        Some("1".to_owned())
    );

    drop(reader);
    store.checkpoint().await.expect("the scrub's checkpoint");

    assert_eq!(wal_len(dir.path()), 0, "the WAL still holds frames");
    assert_eq!(
        held(dir.path()),
        Vec::<&str>::new(),
        "the deleted job is still on disk"
    );
    drop(store);
}

#[tokio::test]
async fn the_search_index_has_fts5_secure_delete_set_on_sqlite_3_44_or_later() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let connection = Connection::open(dir.path().join("bitwire.db")).expect("open");

    let option: Option<i64> = connection
        .query_row(
            "SELECT v FROM jobs_fts_config WHERE k = 'secure-delete'",
            [],
            |row| row.get(0),
        )
        .optional()
        .expect("read the option");

    let version = rusqlite::version_number();
    assert!(
        version >= 3_044_000,
        "SQLite {version} has no secure-delete for FTS5"
    );
    assert_eq!(option, Some(1));
    drop(store);
}

fn before_private(path: &Path, id: JobId) {
    let mut connection = Connection::open(path).expect("raw open");
    for (name, arity) in [("bw_search_words", 2), ("bw_sort_name", 1)] {
        connection
            .create_scalar_function(name, arity, FunctionFlags::SQLITE_UTF8, |_| Ok(String::new()))
            .expect("a store function");
    }
    embedded::migrations::runner()
        .set_target(Target::Version(BEFORE_PRIVATE))
        .run(&mut connection)
        .expect("the schema before private downloads");
    let queue = QueueId::from_parts(1, 1).to_string();
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [&queue],
        )
        .expect("queue");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
             VALUES (?1, ?2, 'old.iso', 'https://example.com/old.iso', 'queued', 0)",
            [id.to_string(), queue],
        )
        .expect("job");
}

#[tokio::test]
async fn the_marker_reads_back_after_a_reopen_and_older_rows_read_ordinary() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let old = JobId::from_parts(9, 9);
    before_private(&path, old);
    let store = SqliteStore::open(&path).expect("migrate");
    let private = job(1, true);
    store
        .commit(vec![StateWrite::put_job(private.clone())])
        .await
        .expect("store");
    drop(store);

    let store = SqliteStore::open(&path).expect("reopen");

    let read = |id| store.job(id);
    assert!(!read(old).await.expect("read").expect("old").placement.is_private_download);
    assert!(
        read(private.id)
            .await
            .expect("read")
            .expect("private")
            .placement.is_private_download
    );
}

#[tokio::test]
async fn a_stored_marker_other_than_zero_or_one_reads_private() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let ordinary = job(1, false);
    let store = stored(dir.path(), &ordinary).await;
    let connection = Connection::open(&path).expect("open");
    connection
        .execute("UPDATE jobs SET private_download = 7", [])
        .expect("mark");

    let read = store.job(ordinary.id).await.expect("read").expect("stored");

    assert!(read.placement.is_private_download, "a marker of 7 read ordinary");
}

/// A crash before the checkpoint leaves the next start's scrub to make it.
#[tokio::test]
async fn deleting_a_private_job_marks_the_scrub_owed_across_a_reopen() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    drop(stored_then_deleted(dir.path(), job(1, true)).await);

    let store = SqliteStore::open(&path).expect("reopen");

    assert_eq!(
        store.setting(SCRUB_OWED).await.expect("read"),
        Some("1".to_owned())
    );
}
