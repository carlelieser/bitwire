//! Request options beyond `job.add`, over the real HTTP adapter: a probe
//! sends its cookie and headers to the origin only, and a job whose
//! options change keeps the old ones for the attempt in progress and sends
//! the new ones from its next attempt. The clock never moves.

use std::sync::Arc;

use crate::support::until;
use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, JobChange, Layers, NewJob, Ports, RequestChange, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::request::{RequestContext, Secret};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink};
use bw_testkit::server::{Fault, FaultServer, Gate, Recorded, Redirect, Resource};

const BODY: &[u8] = b"a body long enough to be held part of the way through";
const PATH: &str = "/files/private.bin";
const OLD: &str = "session=old-s3cret";
const NEW: &str = "session=new-s3cret";
const TOKEN: &str = "Bearer t0ken-s3cret";
const AGENT: &str = "Mozilla/5.0 (Bitwire test)";

struct Setup {
    data: tempfile::TempDir,
    folder: tempfile::TempDir,
}

impl Setup {
    fn new() -> Self {
        Self {
            data: tempfile::tempdir().expect("temp dir"),
            folder: tempfile::tempdir().expect("temp dir"),
        }
    }

    async fn engine(&self) -> Engine {
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let store = SqliteStore::open(&self.data.path().join("bitwire.db")).expect("open");
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: Arc::new(store),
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
        };
        let settings = Settings::new(self.folder.path().to_owned());
        Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts")
    }
}

fn context(cookies: &str) -> RequestContext {
    RequestContext {
        cookies: Some(Secret::new(cookies)),
        headers: vec![("Authorization".to_owned(), Secret::new(TOKEN))],
        user_agent: Some(AGENT.to_owned()),
        ..RequestContext::default()
    }
}

fn cookie(request: &Recorded) -> Option<&str> {
    request.header("cookie")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_probe_sends_cookies_and_headers_to_the_origin_only() {
    let origin = FaultServer::start().await;
    let elsewhere = FaultServer::start().await;
    elsewhere.serve(PATH, Resource::new(BODY));
    origin.redirect(PATH, Redirect::new(302, elsewhere.url(PATH).as_str()));
    let setup = Setup::new();
    let engine = setup.engine().await;

    let probe = engine
        .probe(Locator::Url(origin.url(PATH)), context(OLD))
        .await
        .expect("probe");

    assert_eq!(probe.size, Some(BODY.len() as u64));
    let asked = origin.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(cookie(&asked[0]), Some(OLD));
    assert_eq!(asked[0].header("authorization"), Some(TOKEN));
    assert_eq!(asked[0].header("user-agent"), Some(AGENT));
    let redirected = elsewhere.requests();
    assert_eq!(redirected.len(), 1, "{redirected:?}");
    assert_eq!(cookie(&redirected[0]), None);
    assert_eq!(redirected[0].header("authorization"), None);
    assert_eq!(redirected[0].header("user-agent"), Some(AGENT));
    assert_eq!(engine.jobs().await.expect("jobs"), Vec::new(), "nothing added");
    engine.stop().await;
}

/// Replaces the cookie and removes the header of the running job `id`.
async fn change_while_running(engine: &Engine, id: JobId) {
    let change = JobChange {
        request: RequestChange {
            cookies: Some(Some(Secret::new(NEW))),
            headers: Some(Vec::new()),
            ..RequestChange::default()
        },
        ..JobChange::default()
    };
    engine.update_job(id, change).await.expect("update");
}

/// A server whose first range holds after a few bytes until `Gate::open`.
fn holding_server(server: &FaultServer) -> Gate {
    server.serve(PATH, Resource::new(BODY));
    let gate = Gate::new();
    let held = Fault::Held {
        after: 8,
        gate: gate.clone(),
    };
    server.inject(PATH, held.clone());
    server.inject(PATH, held);
    gate
}

async fn add_with_old_options(engine: &Engine, server: &FaultServer) -> JobId {
    let job = AddJob {
        input: Locator::Url(server.url(PATH)),
        directory: None,
        queue: None,
    };
    let new = NewJob {
        context: context(OLD),
        ..job.into()
    };
    engine.add(new).await.expect("add").id
}

fn carries_old(request: &Recorded) -> bool {
    cookie(request) == Some(OLD) && request.header("authorization") == Some(TOKEN)
}

fn carries_new(request: &Recorded) -> bool {
    let is_agent_kept = request.header("user-agent") == Some(AGENT);
    cookie(request) == Some(NEW) && request.header("authorization").is_none() && is_agent_kept
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_reaches_the_next_attempt_and_not_the_running_one() {
    let server = FaultServer::start().await;
    let gate = holding_server(&server);
    let setup = Setup::new();
    let engine = setup.engine().await;
    let id = add_with_old_options(&engine, &server).await;
    gate.held().await;

    change_while_running(&engine, id).await;
    let before_pause = server.requests();
    assert_eq!(engine.job(id).await.expect("job").state, State::Active);
    engine.pause(id).await.expect("pause");
    engine.resume(id).await.expect("resume");
    gate.open();
    until(|| async { engine.job(id).await.expect("job").state == State::Complete }).await;

    assert_eq!(before_pause.len(), 2, "a probe and a range: {before_pause:?}");
    assert!(before_pause.iter().all(carries_old), "{before_pause:?}");
    let next = &server.requests()[2..];
    assert!(!next.is_empty(), "the next attempt asked again");
    assert!(next.iter().all(carries_new), "{next:?}");
    let saved = std::fs::read(setup.folder.path().join("private.bin")).expect("file");
    assert_eq!(saved, BODY);
    engine.stop().await;
}
