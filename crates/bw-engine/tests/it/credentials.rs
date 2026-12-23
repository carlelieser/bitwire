//! A job's credentials end to end, over the real HTTP adapter and a
//! database file: they sign in when the server asks, a link's user name
//! and password move into them and out of every record, nothing on disk
//! holds them in plain text, and a job whose sign-in was refused resumes
//! from its part once `job.update` gives new ones. The clock moves only
//! when a test moves it; each server sees one job's requests one after
//! another, as a single connection sends them.

use crate::support;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, JobChange, Layers, NewJob, Ports, RequestChange, Settings};
use bw_core::api::job::JobView;
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AuthScheme, FailureDetail, StatePort};
use bw_core::request::{Credentials, Login, RequestContext, Secret};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink, Sleeper};
use bw_testkit::server::{Fault, FaultServer, Scheme, SignIn};

const PATH: &str = "/files/private.bin";
const USER: &str = "ann-us3r";
const PASSWORD: &str = "pa55-s3cret";
const NEW_PASSWORD: &str = "n3w-pa55";
/// Many blocks, under two minimum segments, so one connection fetches it.
const SECOND: Duration = Duration::from_secs(1);
const SIZE: usize = 1024 * 1024;
const HALF: u64 = 512 * 1024;

struct Setup {
    store: SqliteStore,
    events: Arc<RecordingSink>,
    clock: Arc<ManualClock>,
    data: tempfile::TempDir,
    folder: tempfile::TempDir,
    engine: Engine,
}

impl Setup {
    async fn new() -> Self {
        let data = tempfile::tempdir().expect("temp dir");
        let folder = tempfile::tempdir().expect("temp dir");
        let store = SqliteStore::open(&data.path().join("bitwire.db")).expect("open");
        let events = Arc::new(RecordingSink::default());
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: Arc::new(store.clone()),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock: clock.clone(),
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
            store,
            events,
            clock,
            data,
            folder,
            engine,
        }
    }

    async fn add(&self, input: Locator, credentials: Option<Credentials>) -> JobId {
        let job = AddJob {
            input,
            directory: None,
            queue: None,
        };
        let new = NewJob {
            context: RequestContext {
                credentials,
                ..RequestContext::default()
            },
            ..job.into()
        };
        self.engine.add(new).await.expect("add").id
    }

    async fn reaches(&self, id: JobId, is_reached: impl Fn(State) -> bool) -> State {
        let watched = support::Watched {
            engine: &self.engine,
            events: &self.events,
        };
        watched.reaches(id, is_reached).await
    }

    async fn ended(&self, id: JobId) -> State {
        self.reaches(id, |state| matches!(state, State::Complete | State::Failed(_)))
            .await
    }

    /// Gives the job `secret` as its new password with `job.update`, then
    /// retries it.
    async fn sign_in_again(&self, id: JobId, secret: &str) {
        let change = JobChange {
            request: RequestChange {
                credentials: Some(Some(password(secret))),
                ..RequestChange::default()
            },
            ..JobChange::default()
        };
        self.engine.update_job(id, change).await.expect("new credentials");
        self.engine.retry(id, false).await.expect("retry");
    }

    /// Everything the engine reports or keeps of the job, as text.
    async fn reported(&self, id: JobId) -> String {
        let (job, log) = self.engine.job_and_log(id, None).await.expect("job and log");
        let view = serde_json::to_string(&JobView::new(&job, |_| true)).expect("a view serializes");
        format!("{job:?} {view} {log:?} {:?}", self.events.events())
    }
}

fn failed_with(state: State) -> Option<JobErrorKind> {
    match state {
        State::Failed(failure) => Some(failure.kind),
        _ => None,
    }
}

fn body() -> Vec<u8> {
    (0..SIZE).map(|index| (index % 251) as u8).collect()
}

async fn protected(schemes: &[Scheme], password: &str) -> FaultServer {
    let server = FaultServer::start().await;
    server.serve(PATH, bw_testkit::server::Resource::new(body()));
    server.protect(PATH, SignIn::new(schemes, USER, password));
    server
}

fn password(secret: &str) -> Credentials {
    Credentials {
        login: Login::Password {
            user_name: Secret::new(USER),
            password: Secret::new(secret),
        },
        can_send_unencrypted: true,
    }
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
async fn a_link_with_a_login_signs_in_and_keeps_it_out_of_every_record() {
    let server = protected(&[Scheme::DigestSha256, Scheme::Basic], PASSWORD).await;
    let setup = Setup::new().await;
    let mut link = server.url(PATH);
    link.set_username(USER).expect("a user name");
    link.set_password(Some(PASSWORD)).expect("a password");

    let id = setup.add(Locator::Url(link), None).await;

    assert_eq!(setup.ended(id).await, State::Complete);
    let saved = std::fs::read(setup.folder.path().join("private.bin")).expect("downloaded file");
    assert_eq!(saved, body());
    assert_eq!(
        setup.engine.job(id).await.expect("job").input,
        Locator::Url(server.url(PATH))
    );
    let reported = setup.reported(id).await;
    for secret in [USER, PASSWORD] {
        assert!(!reported.contains(secret), "{secret} is reported: {reported}");
    }
    setup.engine.stop().await;
    let stored = stored_bytes(setup.data.path());
    for secret in [USER, PASSWORD] {
        assert!(!holds(&stored, secret), "{secret} is stored in plain text");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_sign_in_fails_the_job_with_how_the_server_asked() {
    let server = protected(&[Scheme::Basic], PASSWORD).await;
    let setup = Setup::new().await;

    let id = setup.add(Locator::Url(server.url(PATH)), None).await;

    assert_eq!(
        failed_with(setup.ended(id).await),
        Some(JobErrorKind::AuthRequired)
    );
    let job = setup.engine.job(id).await.expect("job");
    assert_eq!(job.error_detail, Some(FailureDetail::SignInNeeded));
    let challenge = job.error_challenge.expect("the challenge");
    assert_eq!(challenge.origin, server.url("/").origin().ascii_serialization());
    assert_eq!(challenge.schemes, [AuthScheme::Basic]);
    assert_eq!(challenge.realm.as_deref(), Some("files@example.test"));
    setup.engine.stop().await;
    let reopened = setup.store.job(id).await.expect("read");
    assert_eq!(
        reopened.expect("stored").error_challenge,
        Some(challenge),
        "kept in the database"
    );
}

/// The sleep a job spends in `Waiting`, which begins after the state shows.
fn is_backoff(sleeper: &Sleeper) -> bool {
    sleeper.due - sleeper.started < SECOND
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_sign_in_resumes_from_its_part_with_new_credentials() {
    let server = protected(&[Scheme::Basic], PASSWORD).await;
    server.inject(PATH, Fault::ChangeEtag("\"v1\"".to_owned()));
    server.inject(PATH, Fault::DropAfter(HALF));
    let setup = Setup::new().await;
    let id = setup
        .add(Locator::Url(server.url(PATH)), Some(password(PASSWORD)))
        .await;
    let paused = setup.reaches(id, |state| matches!(state, State::Waiting | State::Failed(_)));
    assert_eq!(paused.await, State::Waiting, "the drop waits to retry");
    setup.clock.sleeping(is_backoff).await;

    server.protect(PATH, SignIn::new(&[Scheme::Basic], USER, NEW_PASSWORD));
    setup.clock.advance(Duration::from_secs(3_600));

    assert_eq!(
        failed_with(setup.ended(id).await),
        Some(JobErrorKind::AuthRequired)
    );
    let job = setup.engine.job(id).await.expect("job");
    assert_eq!(job.error_detail, Some(FailureDetail::SignInRejected));
    let kept = job.completed_bytes;
    assert!(kept > 0, "the part is kept");
    setup.sign_in_again(id, NEW_PASSWORD).await;

    assert_eq!(setup.ended(id).await, State::Complete);
    let saved = std::fs::read(setup.folder.path().join("private.bin")).expect("downloaded file");
    assert_eq!(saved, body());
    let last = server.requests().pop().expect("a request");
    let range = last.range.expect("a range");
    assert!(
        range.starts_with(&format!("bytes={kept}-")),
        "resumed from the part: {range}"
    );
    setup.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_link_on_another_site_is_refused_while_the_job_has_credentials() {
    let server = protected(&[Scheme::Basic], PASSWORD).await;
    let elsewhere = protected(&[Scheme::Basic], PASSWORD).await;
    let setup = Setup::new().await;
    let id = setup
        .add(Locator::Url(server.url("/gone.bin")), Some(password(PASSWORD)))
        .await;
    assert!(matches!(setup.ended(id).await, State::Failed(_)));

    let refused = setup
        .engine
        .refresh_source(id, Locator::Url(elsewhere.url(PATH)))
        .await;

    let Err(bw_app::AppError::RequestOption(refusal)) = refused else {
        panic!("a new link on another site is taken: {refused:?}");
    };
    assert_eq!(refusal.field.name(), "credentials");
    assert!(elsewhere.requests().is_empty(), "the other site is never asked");
    setup
        .engine
        .refresh_source(id, Locator::Url(server.url(PATH)))
        .await
        .expect("the same site");
    assert_eq!(setup.ended(id).await, State::Complete);
    let sent = server.requests().pop().expect("a request");
    assert!(
        sent.header("authorization").is_some(),
        "the job's own site is signed in to"
    );
    assert!(elsewhere.requests().is_empty(), "the other site is never asked");
}
