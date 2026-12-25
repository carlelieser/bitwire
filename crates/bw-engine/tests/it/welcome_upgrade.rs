//! A data folder the schema before `welcome.version` wrote, holding a
//! download, opens with the welcome flow finished, as the engine's settings
//! show it (FEATURES F-5.1). The clock never moves.

use std::path::Path;
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_app::{Engine, Layers, Ports, Settings};
use bw_core::ids::{JobId, QueueId};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, NoPlugins, RecordingSink, SeededRandom};
use refinery::Target;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

mod embedded {
    refinery::embed_migrations!("../bw-store-sqlite/migrations");
}

/// The schema just before `welcome.version`.
const BEFORE_WELCOME: i32 = 25;

/// A database as the schema before `welcome.version` wrote it, holding
/// the default queue and one paused download in it.
fn used_before_welcome(path: &Path) {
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
    let queue = QueueId::from_parts(1, 1).to_string();
    let settings = "INSERT INTO settings (key, value) VALUES ('queues.default', ?1)";
    connection
        .execute(settings, [&queue])
        .expect("default queue's mark");
    let queues = "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Default', 3)";
    connection.execute(queues, [&queue]).expect("queue");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
             VALUES (?1, ?2, 'a.bin', 'https://example.com/a.bin', 'paused:user', 0)",
            params![JobId::from_parts(1, 1).to_string(), queue],
        )
        .expect("job");
}

async fn start(data: &Path, folder: &Path) -> Engine {
    let store = SqliteStore::open(&data.join("bitwire.db")).expect("migrate");
    let ports = Ports {
        plugins: Arc::new(NoPlugins::default()),
        state: Arc::new(store),
        storage: Arc::new(FsStorage::new()),
        protocols: Vec::new(),
        clock: Arc::new(ManualClock::new(Timestamp(1_700_000_000))),
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: Vec::new(),
        credentials: Arc::new(MemoryCredentials::default()),
        random: Arc::new(SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
        instance: bw_testkit::fakes::TEST_INSTANCE,
    };
    let settings = Settings::new(folder.to_owned());
    Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts")
}

#[tokio::test]
async fn a_folder_in_use_before_this_version_opens_with_the_flow_finished() {
    let data = tempfile::tempdir().expect("temp dir");
    let folder = tempfile::tempdir().expect("temp dir");
    used_before_welcome(&data.path().join("bitwire.db"));

    let engine = start(data.path(), folder.path()).await;

    assert_eq!(engine.settings().welcome.version, 1);
}
