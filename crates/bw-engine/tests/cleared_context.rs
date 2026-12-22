//! A `job.update` that clears every request option deletes the job's
//! sealed row through the store's deleting commit, so the row leaves the
//! data folder's files, the WAL included, while the engine still runs;
//! clearing a job's credentials, its only option, does too.

use std::path::Path;
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, JobChange, Layers, NewJob, Ports, RequestChange, Settings};
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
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
        state: store,
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
        clock,
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: Vec::new(),
        credentials: Arc::new(MemoryCredentials::default()),
    };
    let settings = Settings::new(folder.to_owned());
    Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts")
}

fn with(context: RequestContext) -> NewJob {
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

fn cookies() -> (RequestContext, RequestChange) {
    let context = RequestContext {
        cookies: Some(Secret::new("session=s3cret")),
        ..RequestContext::default()
    };
    let clear = RequestChange {
        cookies: Some(None),
        ..RequestChange::default()
    };
    (context, clear)
}

fn credentials() -> (RequestContext, RequestChange) {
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
    (context, clear)
}

#[tokio::test]
async fn clearing_every_option_erases_the_sealed_row_from_the_open_store() {
    for (context, clear) in [cookies(), credentials()] {
        clears_from_the_files(context, clear).await;
    }
}

async fn clears_from_the_files(context: RequestContext, clear: RequestChange) {
    let (data, folder) = (
        tempfile::tempdir().expect("dir"),
        tempfile::tempdir().expect("dir"),
    );
    let store = Arc::new(SqliteStore::open(&data.path().join("bitwire.db")).expect("open"));
    let engine = engine(Arc::clone(&store), folder.path()).await;
    engine.pause_queue(engine.default_queue()).await.expect("pause");
    let id = engine.add(with(context)).await.expect("add").id;
    let sealed = store.request_context(id).await.expect("read").expect("sealed");
    let ciphertext = &sealed.ciphertext[HEADER_BYTES..];
    assert!(holds(data.path(), ciphertext), "the row was written");

    let change = JobChange {
        request: clear,
        ..JobChange::default()
    };
    engine.update_job(id, change).await.expect("clear");

    assert_eq!(store.request_context(id).await.expect("read"), None);
    assert!(
        !holds(data.path(), ciphertext),
        "the cleared row is still on disk"
    );
    engine.stop().await;
}
