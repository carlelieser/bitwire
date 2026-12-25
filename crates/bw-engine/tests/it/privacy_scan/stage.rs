//! What the scan runs on: a home of its own with the data and download
//! folders in it, a server whose answers hold the sentinel, and one run of
//! the engine over the real store.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, NoPlugins, RecordingSink, SeededRandom};
use bw_testkit::server::{FaultServer, Resource, Scheme, SignIn};
use rusqlite::Connection;
use tokio::sync::broadcast;

use crate::support::Watched;
use crate::support::sign_in::body;

pub const SENTINEL: &str = "s3nt1nel";
pub const SERVED: &str = "/s3nt1nel/s3nt1nel-file.bin";
pub const SIGNED: &str = "/s3nt1nel/s3nt1nel-signed.bin";
pub const NAME: &str = "s3nt1nel-name.bin";

/// One run of the engine over the database in `data`.
pub struct Run {
    pub events: Arc<RecordingSink>,
    pub engine: Engine,
    pub warnings: broadcast::Receiver<String>,
}

impl Run {
    pub async fn start(data: &Path, folder: &Path) -> Self {
        let store = SqliteStore::open(&data.join("bitwire.db")).expect("open");
        let events = Arc::new(RecordingSink::default());
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            plugins: Arc::new(NoPlugins::default()),
            state: Arc::new(store),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock,
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: Vec::new(),
            credentials: Arc::new(MemoryCredentials::default()),
            random: Arc::new(SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
        };
        let settings = Settings::new(folder.to_owned());
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        let warnings = engine.warnings();
        Self {
            events,
            engine,
            warnings,
        }
    }

    pub async fn ended(&self, id: JobId) -> State {
        let watched = Watched {
            engine: &self.engine,
            events: &self.events,
        };
        watched
            .reaches(id, |state| matches!(state, State::Complete | State::Failed(_)))
            .await
    }

    /// Stops the engine, and gives every line it logged in this run.
    pub async fn stopped(mut self) -> Vec<String> {
        self.engine.stop().await;
        std::iter::from_fn(|| self.warnings.try_recv().ok()).collect()
    }
}

pub fn add(input: &str, directory: Option<&Path>) -> AddJob {
    AddJob {
        input: Locator::parse(input).expect("a link"),
        directory: directory.map(Path::to_owned),
        queue: None,
    }
}

pub fn raw(data: &Path) -> Connection {
    Connection::open(data.join("bitwire.db")).expect("raw open")
}

/// The folders under a home of the test's own, and a server whose answers
/// hold the sentinel.
pub struct Scene {
    pub _root: tempfile::TempDir,
    pub home: PathBuf,
    pub data: PathBuf,
    pub folder: PathBuf,
    pub chosen: PathBuf,
    pub server: FaultServer,
}

impl Scene {
    pub async fn new() -> Self {
        let root = tempfile::tempdir().expect("temp dir");
        let home = root.path().join("h0me-of-al");
        let data = home.join("data");
        let folder = home.join(format!("{SENTINEL}-downloads"));
        let chosen = folder.join(format!("{SENTINEL}-folder"));
        std::fs::create_dir_all(&data).expect("data folder");
        std::fs::create_dir_all(&chosen).expect("chosen folder");
        let server = FaultServer::start().await;
        let served = Resource {
            etag: Some(format!("\"{SENTINEL}-etag\"")),
            ..Resource::new(body())
        };
        server.serve(SERVED, served);
        server.serve(SIGNED, Resource::new(body()));
        let sign_in = SignIn {
            realm: format!("{SENTINEL}-realm"),
            ..SignIn::new(&[Scheme::Basic], &user(), "the-password")
        };
        server.protect(SIGNED, sign_in);
        Self {
            _root: root,
            home,
            data,
            folder,
            chosen,
            server,
        }
    }

    pub fn link(&self, path: &str) -> String {
        self.server.url(path).to_string()
    }
}

pub fn user() -> String {
    format!("{SENTINEL}-user")
}
