//! The old sealed row must leave the data folder's files, the WAL included,
//! while the engine still runs.

use std::path::Path;
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, JobChange, Layers, NewJob, Ports, RequestChange, Settings};
use bw_core::locator::Locator;
use bw_core::ports::{SealedContext, StatePort};
use bw_core::request::{Credentials, Login, RequestContext, Secret};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink};

const URL: &str = "https://example.com/files/private.bin";
/// The header, format version, key id, and revision, before the sealed JSON.
const HEADER_BYTES: usize = 21;

fn holds(dir: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir)
        .expect("data folder")
        .map(|entry| std::fs::read(entry.expect("entry").path()).expect("read"))
        .any(|bytes| bytes.windows(needle.len()).any(|window| window == needle))
}

async fn engine(store: Arc<SqliteStore>, folder: &Path) -> Engine {
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let ports = Ports {
        plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
        state: store,
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
        clock,
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: Vec::new(),
        credentials: Arc::new(MemoryCredentials::default()),
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
        instance: bw_testkit::fakes::TEST_INSTANCE,
        data_dir: None,
    };
    let settings = Settings::new(folder.to_owned());
    Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts")
}

fn with_context(context: RequestContext) -> NewJob {
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        context,
        ..job.into()
    }
}

fn cookies_and_user_agent() -> RequestContext {
    RequestContext {
        cookies: Some(Secret::new("session=s3cret")),
        user_agent: Some("Bitwire-Test/1".to_owned()),
        ..RequestContext::default()
    }
}

async fn changed(context: RequestContext, request: RequestChange) -> (Option<SealedContext>, bool) {
    let (data, folder) = (
        tempfile::tempdir().expect("dir"),
        tempfile::tempdir().expect("dir"),
    );
    let store = Arc::new(SqliteStore::open(&data.path().join("bitwire.db")).expect("open"));
    let engine = engine(Arc::clone(&store), folder.path()).await;
    engine.pause_queue(engine.default_queue()).await.expect("pause");
    let id = engine.add(with_context(context)).await.expect("add").id;
    let sealed = store.request_context(id).await.expect("read").expect("sealed");
    let ciphertext = &sealed.ciphertext[HEADER_BYTES..];
    assert!(holds(data.path(), ciphertext), "the row was written");
    let change = JobChange {
        request,
        ..JobChange::default()
    };

    engine.update_job(id, change).await.expect("update");

    let stored = store.request_context(id).await.expect("read");
    let has_trace = holds(data.path(), ciphertext);
    engine.stop().await;
    (stored, has_trace)
}

#[tokio::test]
async fn clearing_every_option_erases_the_sealed_row_from_the_open_store() {
    let context = RequestContext {
        cookies: Some(Secret::new("session=s3cret")),
        ..RequestContext::default()
    };
    let clear = RequestChange {
        cookies: Some(None),
        ..RequestChange::default()
    };

    let (stored, has_trace) = changed(context, clear).await;

    assert_eq!(stored, None);
    assert!(!has_trace, "the cleared row is still on disk");
}

#[tokio::test]
async fn clearing_one_option_of_several_erases_the_old_row_from_the_open_store() {
    let clear = RequestChange {
        cookies: Some(None),
        ..RequestChange::default()
    };

    let (stored, has_trace) = changed(cookies_and_user_agent(), clear).await;

    assert!(stored.is_some(), "the user agent is still stored");
    assert!(!has_trace, "the replaced row is still on disk");
}

#[tokio::test]
async fn replacing_headers_erases_the_old_row_from_the_open_store() {
    let context = RequestContext {
        headers: vec![("Authorization".to_owned(), Secret::new("Bearer old-token"))],
        ..cookies_and_user_agent()
    };
    let replace = RequestChange {
        headers: Some(vec![(
            "Authorization".to_owned(),
            Secret::new("Bearer new-token"),
        )]),
        ..RequestChange::default()
    };

    let (stored, has_trace) = changed(context, replace).await;

    assert!(stored.is_some(), "the new headers are stored");
    assert!(!has_trace, "the replaced row is still on disk");
}

#[tokio::test]
async fn clearing_the_credentials_erases_their_row_from_the_open_store() {
    let login = Login::Password {
        user_name: Secret::new("ann"),
        password: Secret::new("s3cret"),
    };
    let context = RequestContext {
        credentials: Some(Credentials {
            login,
            can_send_unencrypted: false,
        }),
        ..RequestContext::default()
    };
    let clear = RequestChange {
        credentials: Some(None),
        ..RequestChange::default()
    };

    let (stored, has_trace) = changed(context, clear).await;

    assert_eq!(stored, None);
    assert!(!has_trace, "the cleared credentials are still on disk");
}
