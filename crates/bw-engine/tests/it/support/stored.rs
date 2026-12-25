//! An engine over the real HTTP adapter and a database file, whose jobs
//! carry saved cookies, a header, and a user agent. Its clock never moves.

use std::path::Path;
use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, NewJob, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{SealedContext, StatePort, StateWrite};
use bw_core::request::{RequestContext, Secret};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, RecordingSink};
use bw_testkit::server::{FaultServer, Recorded};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

pub const EXPIRED: &str = "/files/expired.bin";
pub const FRESH: &str = "/files/fresh.bin";
pub const COOKIE: &str = "session=c00k1e-s3cret";
pub const TOKEN: &str = "Bearer t0ken-s3cret";
pub const AGENT: &str = "Mozilla/5.0 (Bitwire test)";

pub struct Stored {
    pub engine: Engine,
    pub store: Arc<SqliteStore>,
    pub credentials: Arc<MemoryCredentials>,
    pub events: Arc<RecordingSink>,
    pub data: tempfile::TempDir,
    _folder: tempfile::TempDir,
}

pub fn secrets() -> RequestContext {
    RequestContext {
        cookies: Some(Secret::new(COOKIE)),
        headers: vec![("Authorization".to_owned(), Secret::new(TOKEN))],
        user_agent: Some(AGENT.to_owned()),
        ..RequestContext::default()
    }
}

pub fn user_agent() -> RequestContext {
    RequestContext {
        user_agent: Some(AGENT.to_owned()),
        ..RequestContext::default()
    }
}

pub fn carries_secrets(request: &Recorded) -> bool {
    request.header("cookie") == Some(COOKIE) && request.header("authorization") == Some(TOKEN)
}

pub fn carries_no_secret(request: &Recorded) -> bool {
    request.header("cookie").is_none() && request.header("authorization").is_none()
}

/// What `server` was asked for at `path`.
pub fn asked(server: &FaultServer, path: &str) -> Vec<Recorded> {
    let requests = server.requests().into_iter();
    requests.filter(|request| request.path == path).collect()
}

impl Stored {
    pub async fn start() -> Self {
        let data = tempfile::tempdir().expect("temp dir");
        let folder = tempfile::tempdir().expect("temp dir");
        let store = Arc::new(SqliteStore::open(&data.path().join("bitwire.db")).expect("open"));
        let credentials = Arc::new(MemoryCredentials::default());
        let events = Arc::new(RecordingSink::default());
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: store.clone(),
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
            instance: bw_testkit::fakes::TEST_INSTANCE,
        };
        let settings = Settings::new(folder.path().to_owned());
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Self {
            engine,
            store,
            credentials,
            events,
            data,
            _folder: folder,
        }
    }

    /// Adds a job for [`EXPIRED`] on `server`, never served there, with
    /// `context`, and waits for it to fail.
    pub async fn failed_job(&self, server: &FaultServer, context: RequestContext) -> JobId {
        let job = AddJob {
            input: Locator::Url(server.url(EXPIRED)),
            directory: None,
            queue: None,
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
    pub async fn ended(&self, id: JobId) -> State {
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

    /// The sealed bytes of the job's row, after its header.
    pub async fn ciphertext(&self, id: JobId) -> Vec<u8> {
        let row = self.store.request_context(id).await.expect("read");
        row.expect("a row").ciphertext[HEADER_LEN..].to_vec()
    }

    /// Whether any file of the data folder holds `needle`.
    pub fn holds(&self, needle: &[u8]) -> bool {
        on_disk(self.data.path(), needle)
    }

    /// Replaces the job's row with `plain`, a JSON that may hold no
    /// origin, sealed under the job's current revision.
    pub async fn put_unbound_row(&self, id: JobId, plain: &[u8]) {
        let revision = self.engine.job(id).await.expect("job").context_revision;
        let sealed = self.sealed_by_hand(id, revision, plain);
        let write = StateWrite::PutRequestContext { job: id, sealed };
        self.store.commit(vec![write]).await.expect("commit");
    }

    /// `plain` sealed for `id` at `revision` as ARCHITECTURE §5 lays a row
    /// out, under the data folder's only key.
    fn sealed_by_hand(&self, id: JobId, revision: u32, plain: &[u8]) -> SealedContext {
        let names = self.credentials.names();
        let stored = self.credentials.secret(&names[0]).expect("the key");
        let key = hex::decode(stored.expose()).expect("hex");
        let key_id = names[0].strip_prefix("request-context-key-").expect("a key name");
        let cipher = XChaCha20Poly1305::new_from_slice(&key).expect("32 bytes");
        let mut header = vec![2];
        header.extend(hex::decode(key_id).expect("a hex id"));
        header.extend(revision.to_be_bytes());
        let mut aad = b"bitwire/request-context\0".to_vec();
        aad.extend_from_slice(&header);
        aad.extend_from_slice(id.to_string().as_bytes());
        let nonce = XNonce::from([9; 24]);
        let payload = Payload {
            msg: plain,
            aad: &aad,
        };
        let mut ciphertext = header;
        ciphertext.extend(cipher.encrypt(&nonce, payload).expect("seals"));
        SealedContext {
            nonce: nonce.to_vec(),
            ciphertext,
        }
    }
}

/// The format version, the key id, and the revision, before the sealed JSON.
const HEADER_LEN: usize = 21;

fn on_disk(data: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(data)
        .expect("data folder")
        .map(|entry| std::fs::read(entry.expect("entry").path()).expect("readable"))
        .any(|bytes| bytes.windows(needle.len()).any(|window| window == needle))
}
