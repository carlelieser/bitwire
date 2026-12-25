//! A server connection over an in-memory pipe, backed by an engine on fakes.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{Engine, Layers, Ports, Settings};
use bw_core::api::events::SUBSCRIBER_BUFFER;
use bw_core::api::{Id, Request, Response, frame_header, frame_len};
use bw_core::ports::{DomainEvent, DrivesPort, EventSink, PluginsPort};
use bw_rpc::{Bounds, ServerConfig, serve_connection};
use bw_testkit::fakes::{FakeDrives, MemoryCredentials, MemoryState, MemoryStorage, PausedClock};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::broadcast;

mod example;
pub mod keyed;
pub mod raw;

pub use example::{BAD, Example, HANGING, MOVED, QUIETING, SLOW, UNSIZED};

pub const TOKEN: &str = "0123456789abcdef";
pub const URL: &str = "https://example.com/file.bin";
/// Longer than any wait a test sets up. The tests run on paused time, which
/// moves only once every task waits, so the bound passes only when nothing
/// but time is left to happen, however slow the runner.
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

struct Broadcast(broadcast::Sender<DomainEvent>);

impl EventSink for Broadcast {
    fn publish(&self, event: DomainEvent) {
        let _ = self.0.send(event);
    }
}

/// A request view's options alone: the tests of options leave the method
/// and the last response to their own.
pub fn options_only(mut request: Value) -> Value {
    if let Some(fields) = request.as_object_mut() {
        fields.remove("method");
        fields.remove("lastResponse");
    }
    request
}

pub struct Peer {
    stream: DuplexStream,
    next_id: i64,
    notifications: VecDeque<Request>,
    pub protocol: Arc<Example>,
    pub storage: Arc<MemoryStorage>,
    pub credentials: Arc<MemoryCredentials>,
    /// What `engine.shutdown` sets.
    pub shutdown: tokio::sync::watch::Receiver<bool>,
    /// The engine's store, for a test that puts many jobs there at once.
    pub state: Arc<MemoryState>,
    config: Arc<ServerConfig>,
    /// The engine the server serves, to reach without a connection.
    pub engine: Engine,
}

pub fn folder() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\downloads")
    } else {
        PathBuf::from("/downloads")
    }
}

/// What a test's engine and server start with besides their protocol and
/// storage.
#[derive(Default)]
pub struct Setup {
    /// Where the engine keeps its request-context key.
    pub credentials: Arc<MemoryCredentials>,
    /// Read over the default settings.
    pub layers: Layers,
    pub bounds: Bounds,
    /// The jobs and queues the engine finds as it starts.
    pub state: Arc<MemoryState>,
    /// How many events each subscriber's buffer holds; the engine's
    /// `SUBSCRIBER_BUFFER` when absent.
    pub subscriber_buffer: Option<usize>,
    /// The plugins the engine runs; none when absent.
    pub plugins: Option<Arc<dyn PluginsPort>>,
    /// The system's drive letters; every one local when absent.
    pub drives: Option<Arc<dyn DrivesPort>>,
}

/// A server for an engine over `protocol` and `storage`.
pub async fn server(protocol: Arc<Example>, storage: Arc<MemoryStorage>) -> Arc<ServerConfig> {
    boot(protocol, storage, Setup::default()).await
}

/// A server for an engine over `protocol` and `storage`, started with `setup`.
pub async fn boot(protocol: Arc<Example>, storage: Arc<MemoryStorage>, setup: Setup) -> Arc<ServerConfig> {
    let (sender, _) = broadcast::channel(setup.subscriber_buffer.unwrap_or(SUBSCRIBER_BUFFER));
    let ports = Ports {
        plugins: setup.plugins.unwrap_or_else(no_plugins),
        state: setup.state,
        storage,
        protocols: vec![protocol],
        clock: Arc::new(PausedClock::default()),
        events: Arc::new(Broadcast(sender.clone())),
        net_env: Arc::new(bw_testkit::fakes::FakeNetEnv::default()),
        verifiers: vec![Arc::new(bw_testkit::fakes::FnvVerifier::default())],
        credentials: setup.credentials,
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives: setup.drives.unwrap_or_else(|| Arc::new(FakeDrives::default())),
        instance: bw_testkit::fakes::TEST_INSTANCE,
    };
    let engine = Engine::start(ports, Settings::new(folder()), setup.layers)
        .await
        .expect("engine starts");
    Arc::new(ServerConfig {
        token: TOKEN.into(),
        engine_version: "9.9.9".into(),
        engine,
        events: Arc::new(move || sender.subscribe()),
        shutdown: tokio::sync::watch::Sender::new(false),
        bounds: setup.bounds,
    })
}

impl Peer {
    pub async fn start() -> Self {
        Self::start_on(MemoryStorage::default()).await
    }

    pub async fn start_on(storage: MemoryStorage) -> Self {
        Self::start_with(storage, Layers::default()).await
    }

    pub async fn start_with(storage: MemoryStorage, layers: Layers) -> Self {
        Self::start_in(
            storage,
            Setup {
                layers,
                ..Setup::default()
            },
        )
        .await
    }

    pub async fn start_in(storage: MemoryStorage, setup: Setup) -> Self {
        let protocol = Arc::new(Example::default());
        let storage = Arc::new(storage);
        let credentials = Arc::clone(&setup.credentials);
        let state = Arc::clone(&setup.state);
        let config = boot(protocol.clone(), storage.clone(), setup).await;
        let shutdown = config.shutdown.subscribe();
        let engine = config.engine.clone();
        let (client, server) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve_connection(server, Arc::clone(&config)));
        Self {
            stream: client,
            next_id: 0,
            notifications: VecDeque::new(),
            protocol,
            storage,
            credentials,
            shutdown,
            state,
            config,
            engine,
        }
    }

    /// Another connection to the same engine, which has said hello.
    pub async fn another(&self) -> Self {
        let (client, server) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve_connection(server, Arc::clone(&self.config)));
        let mut peer = Self {
            stream: client,
            next_id: 0,
            notifications: VecDeque::new(),
            protocol: Arc::clone(&self.protocol),
            storage: Arc::clone(&self.storage),
            credentials: Arc::clone(&self.credentials),
            shutdown: self.config.shutdown.subscribe(),
            state: Arc::clone(&self.state),
            config: Arc::clone(&self.config),
            engine: self.engine.clone(),
        };
        let hello = peer.call("api.hello", hello(TOKEN, &[1])).await;
        assert!(hello.error.is_none(), "hello failed: {hello:?}");
        peer
    }

    /// A peer that has already said hello.
    pub async fn ready() -> Self {
        Self::ready_on(MemoryStorage::default()).await
    }

    pub async fn ready_on(storage: MemoryStorage) -> Self {
        Self::ready_with(storage, Layers::default()).await
    }

    /// A peer that has said hello to an engine reading `layers`.
    pub async fn ready_with(storage: MemoryStorage, layers: Layers) -> Self {
        Self::ready_in(
            storage,
            Setup {
                layers,
                ..Setup::default()
            },
        )
        .await
    }

    /// A peer that has said hello to an engine started with `setup`.
    pub async fn ready_in(storage: MemoryStorage, setup: Setup) -> Self {
        let mut peer = Self::start_in(storage, setup).await;
        let hello = peer.call("api.hello", hello(TOKEN, &[1])).await;
        assert!(hello.error.is_none(), "hello failed: {hello:?}");
        peer
    }

    /// A peer that has said hello to an engine running `plugins`.
    pub async fn ready_with_plugins(plugins: Arc<dyn PluginsPort>) -> Self {
        let setup = Setup {
            plugins: Some(plugins),
            ..Setup::default()
        };
        Self::ready_in(MemoryStorage::default(), setup).await
    }

    pub fn serve(&self, url: &str, body: &[u8]) {
        self.protocol.serve(url, body);
    }

    pub async fn send_raw(&mut self, message: &[u8]) {
        let header = frame_header(message.len()).expect("small message");
        self.stream.write_all(&header).await.expect("write");
        self.stream.write_all(message).await.expect("write");
    }

    async fn receive_any(&mut self) -> Value {
        let read = async {
            let mut header = [0; 4];
            self.stream.read_exact(&mut header).await.expect("read");
            let mut body = vec![0; frame_len(header).expect("frame")];
            self.stream.read_exact(&mut body).await.expect("read");
            serde_json::from_slice::<Value>(&body).expect("JSON")
        };
        tokio::time::timeout(PATIENCE, read).await.expect("a message")
    }

    /// The next response, keeping notifications that arrive first.
    pub async fn receive(&mut self) -> Response {
        loop {
            let message = self.receive_any().await;
            if message.get("method").is_some() {
                self.notifications
                    .push_back(serde_json::from_value(message).expect("notification"));
                continue;
            }
            return serde_json::from_value(message).expect("response");
        }
    }

    pub async fn call(&mut self, method: &str, params: Value) -> Response {
        self.next_id += 1;
        let request = Request::new(Id::Number(self.next_id), method, params);
        self.send_raw(&serde_json::to_vec(&request).expect("request"))
            .await;
        self.receive().await
    }

    /// The result of a call that must succeed.
    pub async fn ok(&mut self, method: &str, params: Value) -> Value {
        let response = self.call(method, params).await;
        response
            .result
            .unwrap_or_else(|| panic!("{method} failed: {:?}", response.error))
    }

    pub async fn notification(&mut self) -> Request {
        if let Some(notification) = self.notifications.pop_front() {
            return notification;
        }
        let message = self.receive_any().await;
        serde_json::from_value(message).expect("a notification")
    }

    /// Skips notifications until one named `method` arrives.
    pub async fn notification_named(&mut self, method: &str) -> Value {
        loop {
            let notification = self.notification().await;
            if notification.method == method {
                return notification.params;
            }
        }
    }
}

fn no_plugins() -> Arc<dyn PluginsPort> {
    Arc::new(bw_testkit::fakes::NoPlugins::default())
}

pub fn hello(token: &str, versions: &[u32]) -> Value {
    json!({ "token": token, "client": { "name": "test", "version": "0" }, "versions": versions })
}
