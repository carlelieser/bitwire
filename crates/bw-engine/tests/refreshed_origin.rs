//! A `job.refreshSource` link and the job's saved secrets, over the real
//! HTTP adapter and a database file: a new link on the same origin keeps
//! them. The first link is never served, so the job fails before the
//! refresh; the clock never moves.

use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, NewJob, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::request::{RequestContext, Secret};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink};
use bw_testkit::server::{FaultServer, Recorded, Resource};

const EXPIRED: &str = "/files/expired.bin";
const FRESH: &str = "/files/fresh.bin";
const COOKIE: &str = "session=c00k1e-s3cret";
const TOKEN: &str = "Bearer t0ken-s3cret";
const AGENT: &str = "Mozilla/5.0 (Bitwire test)";

struct Setup {
    engine: Engine,
    events: Arc<RecordingSink>,
    _data: tempfile::TempDir,
    _folder: tempfile::TempDir,
}

impl Setup {
    async fn new() -> Self {
        let data = tempfile::tempdir().expect("temp dir");
        let folder = tempfile::tempdir().expect("temp dir");
        let store = Arc::new(SqliteStore::open(&data.path().join("bitwire.db")).expect("open"));
        let events = Arc::new(RecordingSink::default());
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            state: store,
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock,
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: Vec::new(),
            credentials: Arc::new(MemoryCredentials::default()),
        };
        let settings = Settings::new(folder.path().to_owned());
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Self {
            engine,
            events,
            _data: data,
            _folder: folder,
        }
    }

    /// Adds a job for `EXPIRED` on `server` with cookies, a header, and a
    /// user agent, and waits for it to fail there.
    async fn failed_job(&self, server: &FaultServer) -> JobId {
        let job = AddJob {
            input: Locator::Url(server.url(EXPIRED)),
            directory: None,
            queue: None,
        };
        let context = RequestContext {
            cookies: Some(Secret::new(COOKIE)),
            headers: vec![("Authorization".to_owned(), Secret::new(TOKEN))],
            user_agent: Some(AGENT.to_owned()),
            ..RequestContext::default()
        };
        let new = NewJob {
            context,
            ..job.into()
        };
        let id = self.engine.add(new).await.expect("add").id;
        assert!(matches!(self.ended(id).await, State::Failed(_)));
        id
    }

    /// Waits for the job to complete or fail, reading it again after each
    /// event the engine publishes.
    async fn ended(&self, id: JobId) -> State {
        let mut published = self.events.published();
        loop {
            published.mark_unchanged();
            let state = self.engine.job(id).await.expect("job").state;
            if matches!(state, State::Complete | State::Failed(_)) {
                return state;
            }
            published.changed().await.expect("the sink lives");
        }
    }
}

fn carries_secrets(request: &Recorded) -> bool {
    request.header("cookie") == Some(COOKIE) && request.header("authorization") == Some(TOKEN)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_link_on_the_same_origin_keeps_the_secrets() {
    let server = FaultServer::start().await;
    server.serve(FRESH, Resource::new(&b"fresh"[..]));
    let setup = Setup::new().await;
    let id = setup.failed_job(&server).await;

    let fresh = Locator::Url(server.url(FRESH));
    setup.engine.refresh_source(id, fresh).await.expect("refreshed");

    assert_eq!(setup.ended(id).await, State::Complete);
    let fetched: Vec<_> = server
        .requests()
        .into_iter()
        .filter(|request| request.path == FRESH)
        .collect();
    assert!(!fetched.is_empty());
    assert!(fetched.iter().all(carries_secrets), "{fetched:?}");
    setup.engine.stop().await;
}
