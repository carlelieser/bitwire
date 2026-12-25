//! A database the schema before the stored sign-in challenge wrote, an
//! engine opened on it, and a server that asks for the link's login.

use crate::support;
use crate::support::flaky_store::FlakyStore;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{Engine, Layers, Ports, Settings};
use bw_core::api::job::JobView;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::ports::StatePort;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink, Sleeper};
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

/// The store's mark of a scrub still owed (A-164).
pub const OWED_MARK: &str = "credentials.scrub_owed";
/// How long the start waits on the credential store (A-105, A-164).
pub const DEADLINE: Duration = Duration::from_secs(10);
/// The checkpoint interval, far from every other wait, so a test tells
/// the owed scrub's retry from the moves' retries.
pub const INTERVAL: Duration = Duration::from_secs(3_600);

/// What an engine opens on: the data folder's store, and the clock.
pub struct Setup {
    pub store: Arc<FlakyStore>,
    pub clock: Arc<ManualClock>,
    credentials: Arc<MemoryCredentials>,
    folder: PathBuf,
}

impl Setup {
    pub fn new(data: &Path, folder: &Path, credentials: &Arc<MemoryCredentials>) -> Self {
        let store = SqliteStore::open(&data.join("bitwire.db")).expect("migrate");
        Self {
            store: Arc::new(FlakyStore::new(store)),
            clock: Arc::new(ManualClock::new(Timestamp(1_700_000_000))),
            credentials: Arc::clone(credentials),
            folder: folder.to_owned(),
        }
    }

    pub async fn open(self) -> Opened {
        let events = Arc::new(RecordingSink::default());
        let clock = Arc::clone(&self.clock);
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: self.store.clone(),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock: clock.clone(),
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: Vec::new(),
            credentials: self.credentials,
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
        };
        let settings = Settings {
            checkpoint_interval: INTERVAL,
            ..Settings::new(self.folder)
        };
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Opened {
            store: self.store,
            events,
            engine,
            clock,
        }
    }

    /// Opens the engine, moving the clock to the end of each wait shorter
    /// than the credential store's deadline as it begins, and gives those
    /// waits in order.
    pub async fn open_driven(self) -> (Opened, Vec<Duration>) {
        let clock = Arc::clone(&self.clock);
        let mut opening = tokio::spawn(self.open());
        let mut waits = Vec::new();
        loop {
            let reached = Arc::clone(&clock);
            let is_retry = move |sleeper: &Sleeper| {
                sleeper.due > reached.elapsed() && sleeper.due - sleeper.started < DEADLINE
            };
            tokio::select! {
                biased;
                opened = &mut opening => return (opened.expect("the start ends"), waits),
                sleeper = clock.sleeping(is_retry) => {
                    waits.push(sleeper.due - sleeper.started);
                    clock.advance_to(sleeper.due);
                }
            }
        }
    }
}

pub struct Opened {
    pub store: Arc<FlakyStore>,
    pub events: Arc<RecordingSink>,
    pub engine: Engine,
    pub clock: Arc<ManualClock>,
}

impl Opened {
    pub async fn start(data: &Path, folder: &Path, credentials: &Arc<MemoryCredentials>) -> Self {
        Setup::new(data, folder, credentials).open().await
    }

    /// The store's owed-scrub mark, as stored.
    pub async fn mark(&self) -> Option<String> {
        self.store.setting(OWED_MARK).await.expect("read the mark")
    }

    /// Every line the engine has written to its log so far, read without waiting.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = self.engine.warnings();
        std::iter::from_fn(|| lines.try_recv().ok()).collect()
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

/// The copy of the data folder's store taken before the migration.
pub fn backup(data: &Path) -> PathBuf {
    SqliteStore::backup_path(&data.join("bitwire.db"), BEFORE_CHALLENGES as u32)
}

/// No file of the data folder holds the login in plain text: the
/// database, its `-wal` and `-shm`, and the copy taken before the
/// migration, which is kept.
pub fn assert_not_stored(data: &Path) {
    assert!(
        backup(data).exists(),
        "the copy taken before the migration is kept"
    );
    let stored: Vec<u8> = std::fs::read_dir(data)
        .expect("data folder")
        .map(|entry| entry.expect("entry").path())
        .flat_map(|path| std::fs::read(path).expect("readable"))
        .collect();
    for secret in [USER, PASSWORD] {
        let is_held = stored
            .windows(secret.len())
            .any(|window| window == secret.as_bytes());
        assert!(!is_held, "{secret} is stored in plain text");
    }
}
