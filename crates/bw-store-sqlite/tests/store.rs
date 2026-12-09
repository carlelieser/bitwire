use bw_core::ids::QueueId;
use bw_core::ports::{QueueRecord, StateErrorKind, StatePort, StateWrite};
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
