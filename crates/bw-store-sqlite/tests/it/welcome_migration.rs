//! A data folder this version first opens counts as set up, so the welcome
//! flow does not show, when it already holds a job, a setting the person
//! set, a mark of something the person did, a queue the person made, or an
//! installed plugin; one holding only what the engine made by itself, or
//! nothing, is new (FEATURES F-5.1).

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::StatePort;
use bw_store_sqlite::SqliteStore;
use refinery::Target;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

mod embedded {
    refinery::embed_migrations!("migrations");
}

/// The schema just before `welcome.version`.
const BEFORE_WELCOME: i32 = 25;

/// The queue the engine makes at its first start.
const DEFAULT_QUEUE: QueueId = QueueId::from_parts(1, 1);

/// Every mark the engine writes into the settings by itself whatever the
/// person does, but the default queue's, which names [`DEFAULT_QUEUE`].
const MARKS: [(&str, &str); 6] = [
    ("history.seen", "1700000000"),
    ("history.highest", "1700000000"),
    ("history.pending", "1700000000"),
    ("history.read", "1700000000"),
    ("history.ageing", "1700000000"),
    ("history.completions", "0"),
];

/// The marks the engine writes only once the person has done something: a
/// download added, a request context sealed for one, a browser's
/// extension connected.
const MARKS_OF_USE: [(&str, &str); 3] = [
    ("history.started", "true"),
    ("contexts.key_id", "00112233445566778899aabbccddeeff"),
    ("capture.connected", "{}"),
];

fn before_welcome(path: &std::path::Path) -> Connection {
    let mut connection = Connection::open(path).expect("raw open");
    // The schema's triggers call the store's functions; what they return
    // does not matter here.
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
        .create_scalar_function("bw_sort_name", 1, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("sort name");
    embedded::migrations::runner()
        .set_target(Target::Version(BEFORE_WELCOME))
        .run(&mut connection)
        .expect("the schema before welcome.version");
    connection
}

fn put_setting(connection: &Connection, key: &str, value: &str) {
    connection
        .execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .expect("setting");
}

/// The engine's marks and its default queue, as its first start leaves
/// a data folder.
fn put_marks(connection: &Connection) {
    for (key, value) in MARKS {
        put_setting(connection, key, value);
    }
    put_setting(connection, "queues.default", &DEFAULT_QUEUE.to_string());
    put_queue(connection, DEFAULT_QUEUE, "Default");
}

fn put_queue(connection: &Connection, id: QueueId, name: &str) {
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, ?2, 3)",
            params![id.to_string(), name],
        )
        .expect("queue");
}

fn put_plugin(connection: &Connection) {
    connection
        .execute(
            "INSERT INTO plugins (id, version, manifest, digest, package, is_verified, grants, settings,
                                  installed_at, updated_at)
             VALUES ('org.example.resolver', '1.0.0', '{}', 'sha256:00', x'00', 0, '[]', '{}', 0, 0)",
            [],
        )
        .expect("plugin");
}

fn put_job(connection: &Connection) {
    let queue = DEFAULT_QUEUE.to_string();
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
             VALUES (?1, ?2, 'a.bin', 'https://example.com/a.bin', 'queued', 0)",
            params![JobId::from_parts(1, 1).to_string(), queue],
        )
        .expect("job");
}

async fn welcome_version(path: &std::path::Path) -> Option<String> {
    let store = SqliteStore::open(path).expect("migrate");
    store.setting("welcome.version").await.expect("read")
}

#[tokio::test]
async fn a_folder_with_a_job_counts_as_set_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let connection = before_welcome(&path);
    put_marks(&connection);
    put_job(&connection);
    drop(connection);

    assert_eq!(welcome_version(&path).await.as_deref(), Some("1"));
}

#[tokio::test]
async fn a_folder_with_a_setting_the_person_set_counts_as_set_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let connection = before_welcome(&path);
    put_marks(&connection);
    put_setting(&connection, "history.retention", "\"30d\"");
    drop(connection);

    assert_eq!(welcome_version(&path).await.as_deref(), Some("1"));
}

#[tokio::test]
async fn a_folder_with_only_the_engines_marks_and_default_queue_is_new() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let connection = before_welcome(&path);
    put_marks(&connection);
    drop(connection);

    assert_eq!(welcome_version(&path).await, None);
}

#[tokio::test]
async fn a_new_folder_is_new() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");

    assert_eq!(welcome_version(&path).await, None);
}

#[tokio::test]
async fn a_folder_with_a_queue_of_the_persons_counts_as_set_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let connection = before_welcome(&path);
    put_marks(&connection);
    put_queue(&connection, QueueId::from_parts(2, 2), "Videos");
    drop(connection);

    assert_eq!(welcome_version(&path).await.as_deref(), Some("1"));
}

#[tokio::test]
async fn a_folder_with_an_installed_plugin_counts_as_set_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let connection = before_welcome(&path);
    put_marks(&connection);
    put_plugin(&connection);
    drop(connection);

    assert_eq!(welcome_version(&path).await.as_deref(), Some("1"));
}

#[tokio::test]
async fn a_folder_with_a_mark_of_use_and_no_job_counts_as_set_up() {
    for (key, value) in MARKS_OF_USE {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("bitwire.db");
        let connection = before_welcome(&path);
        put_marks(&connection);
        put_setting(&connection, key, value);
        drop(connection);

        assert_eq!(welcome_version(&path).await.as_deref(), Some("1"), "{key}");
    }
}
