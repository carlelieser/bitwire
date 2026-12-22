//! A job's request context end to end, over the real HTTP adapter and a
//! database file: its cookie and headers reach the origin they were given
//! for on the probe and every range, never the origin a redirect leads to;
//! nothing on disk holds them in plain text; and after a restart the key
//! in the keychain opens them, while a lost key fails the job as an
//! unreadable context. The clock never moves.

use std::future::Future;
use std::path::Path;
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, NewJob, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, JobRecord, StatePort};
use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::referrer;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink};
use bw_testkit::server::{FaultServer, Recorded, Redirect, Resource};

const BODY: &[u8] = b"behind a sign-in, on another server";
const PATH: &str = "/files/private.bin";
const COOKIE: &str = "session=c00k1e-s3cret";
const TOKEN: &str = "Bearer t0ken-s3cret";
const AGENT: &str = "Mozilla/5.0 (Bitwire test)";
const REFERRER: &str = "https://example.com/page";

struct Setup {
    store: SqliteStore,
    credentials: Arc<MemoryCredentials>,
    data: tempfile::TempDir,
    folder: tempfile::TempDir,
}

impl Setup {
    fn new() -> Self {
        let data = tempfile::tempdir().expect("temp dir");
        let store = SqliteStore::open(&data.path().join("bitwire.db")).expect("open");
        Self {
            store,
            credentials: Arc::default(),
            data,
            folder: tempfile::tempdir().expect("temp dir"),
        }
    }

    async fn engine(&self) -> Engine {
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            state: Arc::new(self.store.clone()),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock,
            events: Arc::new(RecordingSink::default()),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: Vec::new(),
            credentials: self.credentials.clone(),
        };
        let settings = Settings::new(self.folder.path().to_owned());
        Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts")
    }
}

fn context() -> RequestContext {
    RequestContext {
        cookies: Some(Secret::new(COOKIE)),
        headers: vec![("Authorization".to_owned(), Secret::new(TOKEN))],
        user_agent: Some(AGENT.to_owned()),
        referrer: Some(referrer(REFERRER).expect("referrer")),
        ..RequestContext::default()
    }
}

async fn add(engine: &Engine, input: Locator) -> JobId {
    let job = AddJob {
        input,
        directory: None,
        queue: None,
    };
    let new = NewJob {
        context: context(),
        ..job.into()
    };
    engine.add(new).await.expect("add").id
}

/// Waits for the job to complete or fail, letting the servers run meanwhile.
async fn ended(engine: &Engine, id: JobId) -> State {
    let state = || async { engine.job(id).await.expect("job").state };
    until(|| async { matches!(state().await, State::Complete | State::Failed(_)) }).await;
    state().await
}

async fn until<F: Future<Output = bool>>(condition: impl Fn() -> F) {
    while !condition().await {
        tokio::task::yield_now().await;
    }
}

fn carries_secrets(request: &Recorded) -> bool {
    request.header("cookie") == Some(COOKIE) && request.header("authorization") == Some(TOKEN)
}

fn carries_context(request: &Recorded) -> bool {
    request.header("user-agent") == Some(AGENT) && request.header("referer") == Some(REFERRER)
}

/// Every file of the data folder, as bytes: the database and its journals.
fn stored_bytes(data: &Path) -> Vec<u8> {
    let entries = std::fs::read_dir(data).expect("data folder");
    entries
        .flat_map(|entry| std::fs::read(entry.expect("entry").path()).expect("readable"))
        .collect()
}

fn holds(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[tokio::test(flavor = "multi_thread")]
async fn secrets_reach_only_their_origin_and_are_never_stored_in_plain_text() {
    let origin = FaultServer::start().await;
    let elsewhere = FaultServer::start().await;
    elsewhere.serve(PATH, Resource::new(BODY));
    origin.redirect(PATH, Redirect::new(302, elsewhere.url(PATH).as_str()));
    let setup = Setup::new();
    let engine = setup.engine().await;

    let id = add(&engine, Locator::Url(origin.url(PATH))).await;

    assert_eq!(ended(&engine, id).await, State::Complete);
    let saved = std::fs::read(setup.folder.path().join("private.bin")).expect("downloaded file");
    assert_eq!(saved, BODY);
    let (asked, redirected) = (origin.requests(), elsewhere.requests());
    assert!(asked.len() >= 2, "a probe and a range: {asked:?}");
    assert!(
        asked
            .iter()
            .all(|request| carries_secrets(request) && carries_context(request))
    );
    assert!(redirected.len() >= 2, "a probe and a range: {redirected:?}");
    assert!(redirected.iter().all(carries_context));
    assert!(
        redirected
            .iter()
            .all(|request| request.header("cookie").is_none())
    );
    assert!(
        redirected
            .iter()
            .all(|request| request.header("authorization").is_none())
    );

    engine.stop().await;
    let key = setup
        .credentials
        .secret("request-context-key")
        .expect("a key was made");
    let stored = stored_bytes(setup.data.path());
    for plain in ["c00k1e-s3cret", "t0ken-s3cret", AGENT, key.expose()] {
        assert!(!holds(&stored, plain), "the data folder holds {plain:?}");
    }
    let sealed = setup.store.request_context(id).await.expect("read");
    assert!(sealed.is_some(), "the context stays with the job");
}

/// Adds a job while its queue is paused, restarts the engine, with the
/// keychain emptied when `is_key_lost`, and lets the job run.
async fn run_after_restart(is_key_lost: bool) -> (JobRecord, Vec<Recorded>) {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(BODY));
    let setup = Setup::new();
    let first = setup.engine().await;
    let queue = first.default_queue();
    first.pause_queue(queue).await.expect("pause");
    let id = add(&first, Locator::Url(server.url(PATH))).await;
    first.stop().await;
    if is_key_lost {
        setup.credentials.clear();
    }

    let second = setup.engine().await;
    second.resume_queue(queue).await.expect("resume");
    ended(&second, id).await;
    let job = second.job(id).await.expect("job");
    second.stop().await;
    (job, server.requests())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_kept_key_opens_the_context_after_a_restart() {
    let (job, requests) = run_after_restart(false).await;

    assert_eq!(job.state, State::Complete);
    assert!(!requests.is_empty());
    assert!(
        requests
            .iter()
            .all(|request| carries_secrets(request) && carries_context(request))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_key_fails_the_job_as_unreadable_before_any_request() {
    let (job, requests) = run_after_restart(true).await;

    let State::Failed(failure) = job.state else {
        panic!("the job did not fail: {job:?}");
    };
    assert_eq!(failure.kind, JobErrorKind::Storage);
    assert_eq!(job.error_detail, Some(FailureDetail::CredentialsUnreadable));
    assert_eq!(requests, Vec::new(), "nothing was sent without the context");
}
