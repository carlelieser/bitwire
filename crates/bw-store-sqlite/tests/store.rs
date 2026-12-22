use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StateErrorKind, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::{SqliteStore, current_schema, latest_schema};
use bw_testkit::contract;
use rusqlite::Connection;

fn main_queue() -> QueueRecord {
    QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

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
    let queue = main_queue();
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

/// A queued job whose name and URL hold `secret`.
fn queued(queue: QueueId, secret: &str) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 1),
        queue,
        name: format!("{secret}.zip"),
        input: Locator::parse(&format!("https://example.com/{secret}.zip")).expect("URL"),
        state: State::Queued,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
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
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
    }
}

#[tokio::test]
async fn a_purged_job_leaves_nothing_in_the_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let queue = main_queue();
    let secret = "private-holiday-photos";
    let job = queued(queue.id, secret);
    let writes = vec![StateWrite::PutQueue(queue), StateWrite::put_job(job.clone())];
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

/// A database at schema 1 holding three jobs added in the order `ids` lists.
fn schema_one_with_jobs(path: &std::path::Path, ids: &[JobId]) {
    let mut connection = Connection::open(path).expect("raw open");
    let first = refinery::Migration::unapplied("V1__initial", include_str!("../migrations/V1__initial.sql"))
        .expect("migration");
    refinery::Runner::new(&[first])
        .run(&mut connection)
        .expect("schema 1");
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [QueueId::from_parts(1, 1).to_string()],
        )
        .expect("queue");
    for (added, id) in ids.iter().enumerate() {
        connection
            .execute(
                "INSERT INTO jobs (id, queue_id, name, input, state, created_at) VALUES (?1, ?2, 'a.bin', 'https://example.com/a.bin', 'queued', ?3)",
                rusqlite::params![id.to_string(), QueueId::from_parts(1, 1).to_string(), i64::try_from(added).expect("small")],
            )
            .expect("job");
    }
}

#[tokio::test]
async fn migrating_to_schema_two_keeps_the_order_jobs_were_added_in() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let added = [
        JobId::from_parts(9, 3),
        JobId::from_parts(1, 1),
        JobId::from_parts(5, 2),
    ];
    schema_one_with_jobs(&path, &added);

    let store = SqliteStore::open(&path).expect("migrate");

    let jobs = store.jobs(None).await.expect("jobs");
    let order: Vec<(JobId, i64)> = jobs.iter().map(|job| (job.id, job.position)).collect();
    assert_eq!(order, vec![(added[0], 0), (added[1], 1), (added[2], 2)]);
}

/// A database at schema 7 holding queues made in the order `ids` lists.
fn schema_seven_with_queues(path: &std::path::Path, ids: &[QueueId]) {
    let mut connection = Connection::open(path).expect("raw open");
    let sources = [
        ("V1__initial", include_str!("../migrations/V1__initial.sql")),
        (
            "V2__job_position",
            include_str!("../migrations/V2__job_position.sql"),
        ),
        (
            "V3__job_error_message",
            include_str!("../migrations/V3__job_error_message.sql"),
        ),
        ("V4__job_probe", include_str!("../migrations/V4__job_probe.sql")),
        (
            "V5__job_elapsed",
            include_str!("../migrations/V5__job_elapsed.sql"),
        ),
        (
            "V6__job_disk_full",
            include_str!("../migrations/V6__job_disk_full.sql"),
        ),
        (
            "V7__job_retry_at",
            include_str!("../migrations/V7__job_retry_at.sql"),
        ),
    ];
    let migrations: Vec<refinery::Migration> = sources
        .iter()
        .map(|(name, sql)| refinery::Migration::unapplied(name, sql).expect("migration"))
        .collect();
    refinery::Runner::new(&migrations)
        .run(&mut connection)
        .expect("schema 7");
    for id in ids {
        connection
            .execute(
                "INSERT INTO queues (id, name, max_active) VALUES (?1, ?1, 1)",
                [id.to_string()],
            )
            .expect("queue");
    }
}

#[tokio::test]
async fn migrating_to_schema_eight_keeps_the_order_queues_were_made_in() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let made = [
        QueueId::from_parts(1, 1),
        QueueId::from_parts(5, 2),
        QueueId::from_parts(9, 3),
    ];
    schema_seven_with_queues(&path, &[made[2], made[0], made[1]]);

    let store = SqliteStore::open(&path).expect("migrate");

    let queues = store.queues().await.expect("queues");
    let order: Vec<(QueueId, i64)> = queues.iter().map(|queue| (queue.id, queue.position)).collect();
    assert_eq!(order, vec![(made[0], 0), (made[1], 1), (made[2], 2)]);
}

#[tokio::test]
async fn queue_positions_survive_reopening() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let queue = |n: u64, position: i64| QueueRecord {
        id: QueueId::from_parts(n, u128::from(n)),
        name: format!("Queue {n}"),
        max_active: 1,
        directory: None,
        is_paused: false,
        position,
        download_limit: None,
    };
    let (older, newer) = (queue(1, 4), queue(2, 3));
    let store = SqliteStore::open(&path).expect("open");
    let writes = vec![
        StateWrite::PutQueue(older.clone()),
        StateWrite::PutQueue(newer.clone()),
    ];
    store.commit(writes).await.expect("commit");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");

    assert_eq!(reopened.queues().await.expect("queues"), vec![newer, older]);
}
