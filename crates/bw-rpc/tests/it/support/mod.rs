use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{Engine, Layers};
use bw_core::api::{Id, Request, Response, frame_header, frame_len};
use bw_core::ports::PluginsPort;
use bw_rpc::{ServerConfig, serve_connection};
use bw_testkit::fakes::{MemoryCredentials, MemoryState, MemoryStorage};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

mod boot;
mod example;
pub mod keyed;
mod messages;
pub mod raw;

pub use boot::{Setup, boot, server};
pub use example::{BAD, Example, HANGING, MOVED, QUIETING, SLOW, UNSIZED};
pub use messages::{hello, options_only};

pub const TOKEN: &str = "0123456789abcdef";
pub const CAPTURE_TOKEN: &str = "fedcba9876543210";
pub const SCHEMA_VERSION: u32 = 28;
pub const URL: &str = "https://example.com/file.bin";
/// Paused time moves only once every task waits, so this passes only when nothing but time is left, however slow the runner.
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

pub struct Peer {
    stream: DuplexStream,
    next_id: i64,
    notifications: VecDeque<Request>,
    pub protocol: Arc<Example>,
    pub storage: Arc<MemoryStorage>,
    pub credentials: Arc<MemoryCredentials>,
    pub shutdown: tokio::sync::watch::Receiver<bool>,
    pub state: Arc<MemoryState>,
    config: Arc<ServerConfig>,
    pub engine: Engine,
}

pub fn folder() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\downloads")
    } else {
        PathBuf::from("/downloads")
    }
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

    pub async fn ready() -> Self {
        Self::ready_on(MemoryStorage::default()).await
    }

    pub async fn ready_on(storage: MemoryStorage) -> Self {
        Self::ready_with(storage, Layers::default()).await
    }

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

    pub async fn ready_in(storage: MemoryStorage, setup: Setup) -> Self {
        let mut peer = Self::start_in(storage, setup).await;
        let hello = peer.call("api.hello", hello(TOKEN, &[1])).await;
        assert!(hello.error.is_none(), "hello failed: {hello:?}");
        peer
    }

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

    /// Keeps notifications that arrive first.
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

    pub async fn notification_named(&mut self, method: &str) -> Value {
        loop {
            let notification = self.notification().await;
            if notification.method == method {
                return notification.params;
            }
        }
    }
}
