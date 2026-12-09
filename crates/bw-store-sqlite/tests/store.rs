use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StateErrorKind, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::{SqliteStore, current_schema, latest_schema};
use bw_testkit::contract;
use rusqlite::Connection;

#[tokio::test]
async fn in_memory_store_meets_the_contract() {
    contract::state::run(&SqliteStore::in_memory().expect("open")).await;
}

#[tokio::test]
async fn file_store_meets_the_contract() {
    let dir = tempfile::tempdir().expect("temp dir");
    contract::state::run(&SqliteStore::open(&dir.path().join("bitwire.db")).expect("open")).await;
}

#[tokio::test]
async fn data_survives_reopening() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let queue = QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
    };
    let store = SqliteStore::open(&path).expect("open");
    store
        .commit(vec![StateWrite::PutQueue(queue.clone())])
        .await
        .expect("commit");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");

    assert_eq!(reopened.queues().await.expect("queues"), vec![queue]);
}

#[test]
fn new_databases_use_wal_at_the_latest_schema() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    drop(SqliteStore::open(&path).expect("open"));

    let connection = Connection::open(&path).expect("raw open");
    let mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .expect("pragma");

    assert_eq!(mode, "wal");
    assert_eq!(current_schema(&connection).expect("schema"), latest_schema());
    assert!(latest_schema() >= 1);
}

#[test]
fn newer_schemas_are_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    drop(SqliteStore::open(&path).expect("open"));
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute(
            "INSERT INTO refinery_schema_history (version, name, applied_on, checksum) VALUES (?1, 'future', '', '0')",
            [latest_schema() + 1],
        )
        .expect("fake a future migration");
    drop(connection);

    let error = SqliteStore::open(&path).expect_err("newer schema must be refused");

    assert_eq!(error.kind, StateErrorKind::NewerSchema);
}

#[test]
fn reopening_at_the_latest_schema_writes_no_backup() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    drop(SqliteStore::open(&path).expect("open"));
    drop(SqliteStore::open(&path).expect("reopen"));

    let backups = std::fs::read_dir(dir.path())
        .expect("list")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".pre-"))
        .count();

    assert_eq!(backups, 0);
}

/// Every file of the database, the write-ahead log included, as one buffer.
fn database_bytes(dir: &std::path::Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let path = entry.expect("entry").path();
        if path.to_string_lossy().contains("bitwire.db") {
            bytes.extend(std::fs::read(&path).expect("read"));
        }
    }
    bytes
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[tokio::test]
async fn a_purged_job_leaves_nothing_in_the_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let queue = QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
    };
    let secret = "private-holiday-photos";
    let job = JobRecord {
        id: JobId::from_parts(1, 1),
        queue: queue.id,
        name: format!("{secret}.zip"),
        input: Locator::parse(&format!("https://example.com/{secret}.zip")).expect("URL"),
        state: State::Queued,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
        completed_at: None,
    };
    let writes = vec![StateWrite::PutQueue(queue), StateWrite::PutJob(job.clone())];
    store.commit(writes).await.expect("commit");
    store
        .commit(vec![StateWrite::DeleteJob(job.id)])
        .await
        .expect("delete");
    assert!(
        contains(&database_bytes(dir.path()), secret),
        "a plain delete leaves the words behind"
    );

    store.purge().await.expect("purge");

    assert!(!contains(&database_bytes(dir.path()), secret));
    assert_eq!(store.search(secret).await.expect("search"), Vec::new());
}
