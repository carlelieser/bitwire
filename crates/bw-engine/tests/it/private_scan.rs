//! A private download run to its end on the real store and file storage
//! leaves nothing of it in the data folder (FEATURES F-7.3): every file
//! under it, the database, its WAL and shared memory, and the backup the
//! migration wrote as it opened, read as raw bytes, holds no word of its
//! link's host, path, or query, its name, a cookie, or a header, nor the
//! sealed request context's own bytes, read while it was stored, with a
//! context and with none. That holds as it ends, once the engine stops,
//! and once the store is opened again. The downloaded file is the one
//! thing kept, in its own folder.

use crate::support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_app::{AddJob, Batch, Engine, Layers, NewJob, Ports, Settings};
use bw_core::api::add::{AddStart, OnDuplicate};
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::{DomainEvent, JobMatch, SealedContext, StatePort};
use bw_core::request::{RequestContext, Secret};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, MemoryProtocol, RecordingSink};
use refinery::Target;
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

mod embedded {
    refinery::embed_migrations!("../bw-store-sqlite/migrations");
}

/// The schema before private downloads, so the open migrates and writes a
/// backup the scan must read too.
const BEFORE_PRIVATE: i32 = 30;
const LINK: &str = "https://hostsentinel.example/pathsentinel.bin?querysentinel=1";
const NAME: &str = "namesentinel.bin";
const SENTINELS: [&str; 6] = [
    "hostsentinel",
    "pathsentinel",
    "querysentinel",
    "namesentinel",
    "cookiesentinel",
    "headersentinel",
];

fn before_private(path: &Path) {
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
}

struct Private {
    store: SqliteStore,
    events: Arc<RecordingSink>,
    engine: Engine,
}

async fn started(data: &Path, folder: &Path, protocol: Arc<MemoryProtocol>) -> Private {
    let store = SqliteStore::open(&data.join("bitwire.db")).expect("migrate");
    let events = Arc::new(RecordingSink::default());
    let ports = Ports {
        plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
        state: Arc::new(store.clone()),
        storage: Arc::new(FsStorage::new()),
        protocols: vec![protocol],
        clock: Arc::new(ManualClock::new(Timestamp(1_700_000_000))),
        events: events.clone(),
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: Vec::new(),
        credentials: Arc::new(MemoryCredentials::default()),
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
    };
    let settings = Settings::new(folder.to_owned());
    let engine = Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts");
    Private {
        store,
        events,
        engine,
    }
}

fn private(input: &Locator, has_context: bool) -> NewJob {
    let context = RequestContext {
        cookies: Some(Secret::new("cookiesentinel=1")),
        headers: vec![("X-Headersentinel".to_owned(), Secret::new("headersentinel"))],
        ..RequestContext::default()
    };
    let add = AddJob {
        input: input.clone(),
        directory: None,
        queue: None,
    };
    NewJob {
        name: Some(NAME.to_owned()),
        context: if has_context {
            context.bound_to(input)
        } else {
            RequestContext::default()
        },
        is_private_download: true,
        ..add.into()
    }
}

/// Every file under `dir`, at any depth.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found
}

/// The files under `data` holding a sentinel or the bytes of `sealed`,
/// after asserting that the migration's backup was among those read.
fn remembering(data: &Path, sealed: Option<&SealedContext>) -> Vec<PathBuf> {
    let read = files(data);
    let names: Vec<String> = read.iter().map(|path| path.display().to_string()).collect();
    let backup = format!("bitwire.db.pre-{BEFORE_PRIVATE}");
    assert!(
        names.iter().any(|name| name.ends_with(&backup)),
        "the backup was not read: {names:?}"
    );
    let ciphertext = sealed.map(|sealed| sealed.ciphertext.as_slice());
    let needles: Vec<&[u8]> = SENTINELS
        .iter()
        .map(|word| word.as_bytes())
        .chain(ciphertext)
        .collect();
    let holds = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|window| window == needle);
    read.into_iter()
        .filter(|path| {
            let bytes = std::fs::read(path).expect("readable");
            needles.iter().any(|needle| holds(&bytes, needle))
        })
        .collect()
}

/// Asserts that nothing under `data` remembers the job at `moment`.
fn assert_forgotten(data: &Path, sealed: Option<&SealedContext>, moment: &str) {
    let kept = remembering(data, sealed);
    assert_eq!(
        kept,
        Vec::<PathBuf>::new(),
        "{moment}, the data folder remembers it"
    );
}

/// The private job added held, and its sealed context as stored before
/// the job runs.
async fn added_held(opened: &Private, job: NewJob) -> (JobId, Option<SealedContext>) {
    let batch = Batch {
        on_duplicate: OnDuplicate::Error,
        start: AddStart::Paused,
    };
    let id = opened.engine.add_batch(vec![job], batch).await.expect("add").jobs[0].id;
    let sealed = opened.store.request_context(id).await.expect("read");
    (id, sealed)
}

async fn ended(private: &Private, id: JobId) {
    let is_removed = |event: &DomainEvent| matches!(event, DomainEvent::JobRemoved { job } if *job == id);
    support::until(|| async { private.events.events().iter().any(is_removed) }).await;
}

async fn runs_to_its_end_leaving_nothing(has_context: bool) {
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    before_private(&data.path().join("bitwire.db"));
    let input = Locator::parse(LINK).expect("link");
    let protocol = Arc::new(MemoryProtocol::default());
    protocol.serve(&input, b"the private file".to_vec());
    let private_job = private(&input, has_context);
    let opened = started(data.path(), folder.path(), protocol).await;
    let (id, sealed) = added_held(&opened, private_job).await;
    assert_eq!(sealed.is_some(), has_context, "the context as stored");

    opened.engine.resume(id).await.expect("resume");
    ended(&opened, id).await;

    assert!(opened.engine.job(id).await.is_err(), "the row outlived its end");
    let search = JobMatch {
        text: Some(SearchText::parse("namesentinel").expect("words")),
        ..JobMatch::default()
    };
    assert_eq!(opened.store.count_jobs(&search).await.expect("search"), 0);
    let kept: Vec<Vec<u8>> = files(folder.path())
        .iter()
        .map(|file| std::fs::read(file).expect("read"))
        .collect();
    assert_eq!(kept, [b"the private file".to_vec()], "the file is kept, alone");
    assert_forgotten(data.path(), sealed.as_ref(), "as it ends");
    opened.engine.stop().await;
    assert_forgotten(data.path(), sealed.as_ref(), "once the engine stops");
    drop(opened);
    let reopened = SqliteStore::open(&data.path().join("bitwire.db")).expect("reopen");
    assert_forgotten(data.path(), sealed.as_ref(), "once the store opens again");
    drop(reopened);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_private_download_leaves_nothing_in_the_data_folder() {
    runs_to_its_end_leaving_nothing(true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_with_no_request_context_leaves_nothing_in_the_data_folder_either() {
    runs_to_its_end_leaving_nothing(false).await;
}
