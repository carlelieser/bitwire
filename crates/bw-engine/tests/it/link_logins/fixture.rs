//! A database the schema before the stored sign-in challenge wrote, an
//! engine opened on it, and a server that asks for the link's login.

use crate::support;

use std::path::Path;
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{Engine, Layers, Ports, Settings};
use bw_core::api::job::JobView;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink};
use bw_testkit::server::{FaultServer, Resource, Scheme, SignIn};
use refinery::Target;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};
use url::Url;

pub const PATH: &str = "/files/private.bin";
pub const USER: &str = "ann-us3r";
pub const PASSWORD: &str = "pa55-s3cret";
const BODY: &[u8] = b"the protected file";
pub const JOB: JobId = JobId::from_parts(1, 1);

mod embedded {
    refinery::embed_migrations!("../bw-store-sqlite/migrations");
}

/// The schema just before the stored sign-in challenge.
const BEFORE_CHALLENGES: i32 = 15;

/// A database as the schema before the stored sign-in challenge wrote
/// it, holding one job in `state` whose link holds a login.
pub fn stored_before(path: &Path, link: &Url, state: &str) {
    let mut connection = Connection::open(path).expect("raw open");
    // The search triggers call the store's function; its words do not
    // matter here.
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    embedded::migrations::runner()
        .set_target(Target::Version(BEFORE_CHALLENGES))
        .run(&mut connection)
        .expect("the schema before challenges");
    let queue = QueueId::from_parts(1, 1).to_string();
    let queues = "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)";
    connection.execute(queues, [&queue]).expect("queue");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
             VALUES (?1, ?2, 'private.bin', ?3, ?4, 0)",
            params![JOB.to_string(), queue, link.as_str(), state],
        )
        .expect("job");
}

pub struct Opened {
    pub store: SqliteStore,
    pub events: Arc<RecordingSink>,
    pub engine: Engine,
}

impl Opened {
    pub async fn start(data: &Path, folder: &Path, credentials: &Arc<MemoryCredentials>) -> Self {
        let store = SqliteStore::open(&data.join("bitwire.db")).expect("migrate");
        let events = Arc::new(RecordingSink::default());
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: Arc::new(store.clone()),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock,
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: Vec::new(),
            credentials: credentials.clone(),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
        };
        let settings = Settings::new(folder.to_owned());
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Self {
            store,
            events,
            engine,
        }
    }

    /// Waits, event by event, until the job's stored link holds no login.
    pub async fn moved(&self) {
        let mut published = self.events.published();
        for _ in 0..1_000 {
            published.mark_unchanged();
            if !self.engine.job(JOB).await.expect("job").input.has_login() {
                return;
            }
            published.changed().await.expect("the sink lives");
        }
        panic!("the login never moved");
    }

    pub async fn ended(&self) -> State {
        let watched = support::Watched {
            engine: &self.engine,
            events: &self.events,
        };
        watched
            .reaches(JOB, |state| matches!(state, State::Complete | State::Failed(_)))
            .await
    }

    /// The job's view, log, and every event, as text.
    pub async fn reported(&self) -> String {
        let (job, log) = self.engine.job_and_log(JOB, None).await.expect("job and log");
        let view = serde_json::to_string(&JobView::new(&job, |_| true)).expect("a view serializes");
        format!("{view} {log:?} {:?}", self.events.events())
    }
}

pub async fn protected() -> (FaultServer, Url) {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(BODY.to_vec()));
    server.protect(PATH, SignIn::new(&[Scheme::Basic], USER, PASSWORD));
    let mut link = server.url(PATH);
    link.set_username(USER).expect("a user name");
    link.set_password(Some(PASSWORD)).expect("a password");
    (server, link)
}

pub fn assert_hidden(what: &str, text: &str) {
    for secret in [USER, PASSWORD] {
        assert!(!text.contains(secret), "{what} shows {secret}: {text}");
    }
}

/// No file of the data folder holds the login in plain text. The copy
/// made before the migration is the old database as it was, to restore;
/// only the live database and its journals are scanned.
pub fn assert_not_stored(data: &Path) {
    let stored: Vec<u8> = std::fs::read_dir(data)
        .expect("data folder")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| !path.to_string_lossy().contains(".pre-"))
        .flat_map(|path| std::fs::read(path).expect("readable"))
        .collect();
    for secret in [USER, PASSWORD] {
        let is_held = stored
            .windows(secret.len())
            .any(|window| window == secret.as_bytes());
        assert!(!is_held, "{secret} is stored in plain text");
    }
}
