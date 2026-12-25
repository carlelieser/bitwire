//! A job behind a server that asks to sign in, on an engine over the real
//! HTTP adapter and a database file, and what the tests read back of it.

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
use bw_core::request::{Credentials, Login, RequestContext, Secret};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink, Sleeper};
use bw_testkit::server::{FaultServer, Scheme, SignIn};

pub const PATH: &str = "/files/private.bin";
pub const USER: &str = "ann-us3r";
pub const PASSWORD: &str = "pa55-s3cret";
pub const NEW_PASSWORD: &str = "n3w-pa55";
/// Many blocks, under two minimum segments, so one connection fetches it.
const SECOND: Duration = Duration::from_secs(1);
const SIZE: usize = 1024 * 1024;
pub const HALF: u64 = 512 * 1024;

pub struct Setup {
    pub store: SqliteStore,
    pub events: Arc<RecordingSink>,
    pub clock: Arc<ManualClock>,
    pub data: tempfile::TempDir,
    pub folder: tempfile::TempDir,
    pub engine: Engine,
}

impl Setup {
    pub async fn new() -> Self {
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
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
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

    pub async fn add(&self, input: Locator, credentials: Option<Credentials>) -> JobId {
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

    pub async fn reaches(&self, id: JobId, is_reached: impl Fn(State) -> bool) -> State {
        let watched = super::Watched {
            engine: &self.engine,
            events: &self.events,
        };
        watched.reaches(id, is_reached).await
    }

    pub async fn ended(&self, id: JobId) -> State {
        self.reaches(id, |state| matches!(state, State::Complete | State::Failed(_)))
            .await
    }

    /// Gives the job `secret` as its new password with `job.update`, then
    /// retries it.
    pub async fn sign_in_again(&self, id: JobId, secret: &str) {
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
    pub async fn reported(&self, id: JobId) -> String {
        let (job, log) = self.engine.job_and_log(id, None).await.expect("job and log");
        let view = serde_json::to_string(&JobView::new(&job, |_| true)).expect("a view serializes");
        format!("{job:?} {view} {log:?} {:?}", self.events.events())
    }
}

pub fn failed_with(state: State) -> Option<JobErrorKind> {
    match state {
        State::Failed(failure) => Some(failure.kind),
        _ => None,
    }
}

pub fn body() -> Vec<u8> {
    (0..SIZE).map(|index| (index % 251) as u8).collect()
}

pub async fn protected(schemes: &[Scheme], password: &str) -> FaultServer {
    let server = FaultServer::start().await;
    server.serve(PATH, bw_testkit::server::Resource::new(body()));
    server.protect(PATH, SignIn::new(schemes, USER, password));
    server
}

pub fn password(secret: &str) -> Credentials {
    Credentials {
        login: Login::Password {
            user_name: Secret::new(USER),
            password: Secret::new(secret),
        },
        can_send_unencrypted: true,
    }
}

/// Every file anywhere in the data folder, as bytes: the database, its
/// journals, and whatever a subfolder such as `logs/` holds.
pub fn stored_bytes(data: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    for entry in std::fs::read_dir(data).expect("data folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            bytes.extend(stored_bytes(&path));
        } else {
            bytes.extend(std::fs::read(&path).expect("readable"));
        }
    }
    bytes
}

pub fn holds(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

/// The sleep a job spends in `Waiting`, which begins after the state shows.
pub fn is_backoff(sleeper: &Sleeper) -> bool {
    sleeper.due - sleeper.started < SECOND
}
