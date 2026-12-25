//! File work owed for a path that is not valid Unicode never reaches the
//! file its lossy copy names (#598): the store refuses the row, so the
//! next start has nothing to act on. The row is seeded as an engine
//! before the fix stored it, through the store's own write.

#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_app::{Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::ports::{FileWork, RemovalWork, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, NoPlugins, RecordingSink, SeededRandom};

fn ports(store: SqliteStore) -> Ports {
    Ports {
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
    }
}

/// Owes the discard of `path`, as a removal whose work a crash cut short.
async fn owe_discard(store: &SqliteStore, path: &Path) {
    let row = RemovalWork {
        job: JobId::from_parts(1, 1),
        work: FileWork::Discard(path.to_owned()),
    };
    // Refused since #598; before it, the row held a lossy copy of the path.
    let _ = store.commit(vec![StateWrite::PutRemovalWork(row)]).await;
}

#[tokio::test]
async fn a_file_its_lossy_copy_names_survives_a_start_owed_work_for_a_path_that_is_not_unicode() {
    let data = tempfile::tempdir().expect("temp dir");
    let downloads = tempfile::tempdir().expect("temp dir");
    let lossy = downloads.path().join("a\u{fffd}");
    std::fs::create_dir(&lossy).expect("the lossy folder");
    std::fs::write(lossy.join("file"), b"mine").expect("the person's file");
    let owed = downloads.path().join(OsStr::from_bytes(b"a\xff")).join("file");
    let store = SqliteStore::open(&data.path().join("bitwire.db")).expect("open");
    owe_discard(&store, &owed).await;

    let settings = Settings::new(downloads.path().to_owned());
    let engine = Engine::start(ports(store), settings, Layers::default())
        .await
        .expect("engine starts");

    assert_eq!(engine.owed_at_start(), bw_app::OwedAtStart::default());
    let kept = std::fs::read(lossy.join("file")).expect("the person's file is gone");
    assert_eq!(kept, b"mine");
}
