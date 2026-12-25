//! A job's request context end to end, over the real HTTP adapter and a
//! database file: its cookie and headers reach the origin they were given
//! for on the probe and every range, never the origin a redirect leads to;
//! nothing on disk holds them in plain text; and after a restart the key
//! in the keychain opens them, while a lost key fails the job as an
//! unreadable context. The clock never moves.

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
/// Where the page the link was on sits on the origin server.
const PAGE: &str = "/page/r3ferrer-s3cret";

struct Setup {
    store: SqliteStore,
    credentials: Arc<MemoryCredentials>,
    events: Arc<RecordingSink>,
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
            events: Arc::default(),
            data,
            folder: tempfile::tempdir().expect("temp dir"),
        }
    }

    /// The data folder copied to another place while no engine runs, as a
    /// user moving it would; downloads still go to the first one's folder.
    fn moved(&self) -> Self {
        let data = tempfile::tempdir().expect("temp dir");
        for entry in std::fs::read_dir(self.data.path()).expect("data folder") {
            let path = entry.expect("entry").path();
            let name = path.file_name().expect("a file name");
            std::fs::copy(&path, data.path().join(name)).expect("copied");
        }
        let store = SqliteStore::open(&data.path().join("bitwire.db")).expect("open");
        Self {
            store,
            credentials: self.credentials.clone(),
            events: Arc::default(),
            data,
            folder: tempfile::tempdir().expect("temp dir"),
        }
    }

    async fn engine(&self) -> Engine {
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: Arc::new(self.store.clone()),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock,
            events: self.events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: Vec::new(),
            credentials: self.credentials.clone(),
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

fn context(page: &str) -> RequestContext {
    RequestContext {
        cookies: Some(Secret::new(COOKIE)),
        headers: vec![("Authorization".to_owned(), Secret::new(TOKEN))],
        user_agent: Some(AGENT.to_owned()),
        referrer: Some(referrer(page).expect("referrer")),
        ..RequestContext::default()
    }
}

/// Adds a download of [`PATH`] on `server`, linked from its [`PAGE`].
async fn add(engine: &Engine, server: &FaultServer) -> JobId {
    let job = AddJob {
        input: Locator::Url(server.url(PATH)),
        directory: None,
        queue: None,
    };
    let new = NewJob {
        context: context(server.url(PAGE).as_str()),
        ..job.into()
    };
    engine.add(new).await.expect("add").id
}

/// Waits for the job to complete or fail, reading it again after each event
/// the engine publishes.
async fn ended(setup: &Setup, engine: &Engine, id: JobId) -> State {
    let mut published = setup.events.published();
    loop {
        published.mark_unchanged();
        let state = engine.job(id).await.expect("job").state;
        if matches!(state, State::Complete | State::Failed(_)) {
            return state;
        }
        published.changed().await.expect("the sink lives");
    }
}

fn carries_secrets(request: &Recorded) -> bool {
    request.header("cookie") == Some(COOKIE) && request.header("authorization") == Some(TOKEN)
}

/// Whether `request` carries the user agent, and `referer` as its referrer.
fn carries_context(request: &Recorded, referer: &str) -> bool {
    request.header("user-agent") == Some(AGENT) && request.header("referer") == Some(referer)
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

    let id = add(&engine, &origin).await;

    assert_eq!(ended(&setup, &engine, id).await, State::Complete);
    let saved = std::fs::read(setup.folder.path().join("private.bin")).expect("downloaded file");
    assert_eq!(saved, BODY);
    let (asked, redirected) = (origin.requests(), elsewhere.requests());
    assert!(asked.len() >= 2, "a probe and a range: {asked:?}");
    let page = origin.url(PAGE);
    assert!(
        asked
            .iter()
            .all(|request| carries_secrets(request) && carries_context(request, page.as_str()))
    );
    assert!(redirected.len() >= 2, "a probe and a range: {redirected:?}");
    let page_origin = format!("{}/", page.origin().ascii_serialization());
    let carries_no_secret =
        |request: &Recorded| request.header("cookie").is_none() && request.header("authorization").is_none();
    assert!(
        redirected
            .iter()
            .all(|request| carries_context(request, &page_origin) && carries_no_secret(request))
    );

    engine.stop().await;
    assert_sealed_at_rest(&setup, id).await;
}

/// The data folder holds the job's context sealed, and nothing of it, or
/// of the key, in plain text.
async fn assert_sealed_at_rest(setup: &Setup, id: JobId) {
    let names = setup.credentials.names();
    assert_eq!(names.len(), 1, "one key was made: {names:?}");
    let key = setup.credentials.secret(&names[0]).expect("the key");
    let stored = stored_bytes(setup.data.path());
    for plain in [
        "c00k1e-s3cret",
        "t0ken-s3cret",
        "r3ferrer-s3cret",
        AGENT,
        key.expose(),
    ] {
        assert!(!holds(&stored, plain), "the data folder holds {plain:?}");
    }
    let sealed = setup.store.request_context(id).await.expect("read");
    assert!(sealed.is_some(), "the context stays with the job");
}

/// What happens while the engine is stopped.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Between {
    Nothing,
    KeyLost,
    FolderMoved,
}

/// A job run after a restart, and what its server was asked.
struct Run {
    job: JobRecord,
    requests: Vec<Recorded>,
    page: String,
}

/// Adds a job while its queue is paused, restarts the engine after
/// `between`, and lets the job run.
async fn run_after_restart(between: Between) -> Run {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(BODY));
    let setup = Setup::new();
    let first = setup.engine().await;
    let queue = first.default_queue();
    first.pause_queue(queue).await.expect("pause");
    let id = add(&first, &server).await;
    first.stop().await;
    if between == Between::KeyLost {
        setup.credentials.clear();
    }
    let moved = (between == Between::FolderMoved).then(|| setup.moved());

    let restarted = moved.as_ref().unwrap_or(&setup);
    let second = restarted.engine().await;
    second.resume_queue(queue).await.expect("resume");
    ended(restarted, &second, id).await;
    let job = second.job(id).await.expect("job");
    second.stop().await;
    Run {
        job,
        requests: server.requests(),
        page: server.url(PAGE).to_string(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_kept_key_opens_the_context_after_a_restart() {
    let Run { job, requests, page } = run_after_restart(Between::Nothing).await;

    assert_eq!(job.state, State::Complete);
    assert!(!requests.is_empty());
    assert!(
        requests
            .iter()
            .all(|request| carries_secrets(request) && carries_context(request, &page))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_key_fails_the_job_as_unreadable_before_any_request() {
    let Run { job, requests, .. } = run_after_restart(Between::KeyLost).await;

    let State::Failed(failure) = job.state else {
        panic!("the job did not fail: {job:?}");
    };
    assert_eq!(failure.kind, JobErrorKind::Storage);
    assert_eq!(job.failure_detail(), Some(FailureDetail::CredentialsUnreadable));
    assert_eq!(requests, Vec::new(), "nothing was sent without the context");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_data_folder_in_another_place_keeps_its_key() {
    let Run { job, requests, .. } = run_after_restart(Between::FolderMoved).await;

    assert_eq!(job.state, State::Complete);
    assert!(!requests.is_empty());
    assert!(requests.iter().all(carries_secrets));
}
