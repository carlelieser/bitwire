//! An engine over the real HTTP adapter, file storage, and SHA-256
//! verifier, serving one file from a [`FaultServer`]. Its clock moves only
//! when the test moves it.

pub mod capped;
pub mod deadline;
pub mod flaky_store;
pub mod sign_in;
pub mod stored;
pub mod tap;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_digest::DigestVerifier;
use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, NewJob, Ports, SIDECAR_DEADLINE, Settings};
use bw_core::checksum::Checksum;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, MemoryState, RecordingSink};
use bw_testkit::server::{DigestField, FaultServer, Resource};
use sha2::Digest;

pub const PATH: &str = "/files/data.bin";
/// Under two minimum segments, so one connection fetches it all.
pub const SIZE: u64 = 1024 * 1024;

pub struct Download {
    pub server: FaultServer,
    pub clock: Arc<ManualClock>,
    pub engine: Engine,
    pub body: Vec<u8>,
    pub folder: tempfile::TempDir,
    /// Where trashed files go, so no test reaches the user's Trash.
    pub trash: tempfile::TempDir,
}

/// A server holding the test's file at `PATH`, with the `digests` fields,
/// and the file's bytes.
async fn served(digests: Vec<DigestField>) -> (FaultServer, Vec<u8>) {
    let server = FaultServer::start().await;
    let body: Vec<u8> = (0..SIZE).map(|index| (index % 251) as u8).collect();
    let resource = Resource {
        digests,
        ..Resource::new(body.clone())
    };
    server.serve(PATH, resource);
    (server, body)
}

impl Download {
    pub async fn start(settings: impl FnOnce(Settings) -> Settings) -> Self {
        Self::serving(
            vec![DigestField::ReprDigest, DigestField::ContentDigest],
            settings,
        )
        .await
    }

    /// An engine on defaults changed by `settings`, and a file served with
    /// the `digests` fields.
    pub async fn serving(digests: Vec<DigestField>, settings: impl FnOnce(Settings) -> Settings) -> Self {
        let (server, body) = served(digests).await;
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let folder = tempfile::tempdir().expect("temp dir");
        let trash = tempfile::tempdir().expect("temp dir");
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: Arc::new(MemoryState::default()),
            storage: Arc::new(FsStorage::new().with_trash_folder(trash.path().to_owned())),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock: clock.clone(),
            events: Arc::new(RecordingSink::default()),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![Arc::new(DigestVerifier::default())],
            credentials: Arc::new(MemoryCredentials::default()),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
        };
        let settings = settings(Settings {
            checkpoint_interval: Duration::from_secs(3_600),
            ..Settings::new(folder.path().to_owned())
        });
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Self {
            server,
            clock,
            engine,
            body,
            folder,
            trash,
        }
    }

    /// The deadline of a sidecar lookup on this engine's clock.
    pub fn deadline(&self) -> deadline::Deadline<'_> {
        deadline::Deadline {
            clock: &self.clock,
            length: SIDECAR_DEADLINE,
        }
    }

    pub fn locator(&self, path: &str) -> Locator {
        Locator::Url(self.server.url(path))
    }

    pub async fn add(&self, checksum: Checksum) -> JobId {
        let job = AddJob {
            input: self.locator(PATH),
            directory: None,
            queue: None,
        };
        let new = NewJob {
            checksums: vec![checksum],
            ..job.into()
        };
        self.engine.add(new).await.expect("add").id
    }

    pub async fn state(&self, id: JobId) -> State {
        self.engine.job(id).await.expect("job").state
    }

    pub fn ranges_asked(&self) -> Vec<Option<String>> {
        let requests = self.server.requests().into_iter();
        requests.map(|request| request.range).collect()
    }
}

/// How long [`until`] lets a condition take before the test fails: a bound
/// that stops broken code, far past what any outcome here needs.
const UNTIL_BOUND: Duration = Duration::from_secs(60);

/// Lets the engine and the server run until `condition` holds, failing the
/// test past [`UNTIL_BOUND`]. Nothing here moves the clock, so how long
/// this takes changes no outcome.
pub async fn until<F: Future<Output = bool>>(condition: impl Fn() -> F) {
    let wait = async {
        while !condition().await {
            tokio::task::yield_now().await;
        }
    };
    if tokio::time::timeout(UNTIL_BOUND, wait).await.is_err() {
        panic!("the condition did not hold within {UNTIL_BOUND:?}");
    }
}

/// The paths the server was asked for, in order.
pub fn paths(server: &FaultServer) -> Vec<String> {
    let requests = server.requests().into_iter();
    requests.map(|request| request.path).collect()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The most times [`Watched::reaches`] reads a job again before it gives
/// up: far more events than one download publishes.
const MAX_LOOKS: u32 = 100_000;

/// An engine and the sink its events go to.
pub struct Watched<'a> {
    pub engine: &'a Engine,
    pub events: &'a RecordingSink,
}

impl Watched<'_> {
    /// Waits for the job to reach a state `is_reached` takes, reading it
    /// again after each event the engine publishes. A job that ends in any
    /// other state, or never gets there within [`MAX_LOOKS`] events, fails
    /// the test at once with the state it is in.
    pub async fn reaches(&self, id: JobId, is_reached: impl Fn(State) -> bool) -> State {
        let mut published = self.events.published();
        for _ in 0..MAX_LOOKS {
            published.mark_unchanged();
            let state = self.engine.job(id).await.expect("job").state;
            if is_reached(state) {
                return state;
            }
            let has_ended = matches!(state, State::Complete | State::Failed(_));
            assert!(!has_ended, "job {id} ended {state:?}, not in the state awaited");
            published.changed().await.expect("the sink lives");
        }
        panic!("job {id} did not reach the state awaited within {MAX_LOOKS} events");
    }
}
