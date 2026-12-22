//! A server connection over an in-memory pipe, backed by an engine on fakes.
#![allow(dead_code, reason = "each test file uses a different part")]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use bw_app::{Engine, Layers, Ports, Settings};
use bw_core::api::{Id, Request, Response, frame_header, frame_len};
use bw_core::checksum::Digest;
use bw_core::ids::AdapterId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{
    ByteStream, ContentDigests, DomainEvent, EventSink, Probe, ProtocolError, ProtocolPort,
};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::response::ProbeResponse;
use bw_rpc::{ServerConfig, serve_connection};
use bw_testkit::fakes::{
    FNV1A_64, MemoryCredentials, MemoryProtocol, MemoryState, MemoryStorage, PausedClock,
};
use bytes::Bytes;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::broadcast;
use url::Url;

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

/// Claims every `https://example.com` URL: serves registered bodies,
/// answers 404 for the rest, never answers a probe under `/hang/`, so
/// those jobs stay running until a command stops them, never answers a
/// request for a file under `/slow/` other than [`SLOW`] itself, and
/// reports a probe under `/moved/` as redirected to [`MOVED_TO`]. Each
/// response under `/bad/` sends other bytes than the last, under a content
/// digest none of them match.
#[derive(Default)]
pub struct Example(MemoryProtocol, AtomicU8);

/// A request view's options alone: the tests of options leave the method
/// and the last response to their own.
pub fn options_only(mut request: Value) -> Value {
    if let Some(fields) = request.as_object_mut() {
        fields.remove("method");
        fields.remove("lastResponse");
    }
    request
}

pub const HANGING: &str = "https://example.com/hang/file.bin";
pub const SLOW: &str = "https://example.com/slow/file.bin";
pub const BAD: &str = "https://example.com/bad/file.bin";
pub const MOVED: &str = "https://example.com/moved/file.bin";
/// Where [`MOVED`] ends, with credentials and a signature in the URL.
pub const MOVED_TO: &str =
    "https://user:hunter2@mirror.example.net:8443/t0ken/file.bin?signature=s3cr3t#part";

/// The headers every probe here is answered with; the cookie is a secret.
pub const ANSWER: [(&str, &[u8]); 2] = [
    ("content-type", b"application/octet-stream"),
    ("set-cookie", b"session=c00k1e-s3cret"),
];

fn hangs(locator: &Locator) -> bool {
    matches!(locator, Locator::Url(url) if url.path().starts_with("/hang/"))
}

#[async_trait]
impl ProtocolPort for Example {
    fn id(&self) -> AdapterId {
        AdapterId::new("example")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        let is_example = matches!(locator, Locator::Url(url) if url.host_str() == Some("example.com"));
        if is_example { Handles::Host } else { Handles::No }
    }

    async fn probe(
        &self,
        source: &SourceRef,
        context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        if hangs(&source.locator) {
            std::future::pending::<()>().await;
        }
        let probe = self.0.probe(source, context, options).await?;
        let is_moved = matches!(&source.locator, Locator::Url(url) if url.path().starts_with("/moved/"));
        let redirected_to = is_moved.then(|| Locator::parse(MOVED_TO).expect("test URL"));
        Ok(Probe {
            redirected_to,
            response: Some(ProbeResponse::capture(206, ANSWER)),
            ..probe
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let locator = &request.source.locator;
        let is_slow =
            matches!(locator, Locator::Url(url) if url.path().starts_with("/slow/") && url.as_str() != SLOW);
        if is_slow {
            std::future::pending::<()>().await;
        }
        let is_bad = matches!(locator, Locator::Url(url) if url.path().starts_with("/bad/"));
        let range = request.range.clone();
        let stream = self.0.open(request).await?;
        if !is_bad {
            return Ok(stream);
        }
        let first = self.1.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Spoiled {
            stream,
            first: Some(first),
            digests: wrong_digest(range),
        }))
    }
}

/// A stream whose first byte is replaced, under a digest of no bytes.
struct Spoiled {
    stream: Box<dyn ByteStream>,
    first: Option<u8>,
    digests: ContentDigests,
}

fn wrong_digest(range: std::ops::Range<u64>) -> ContentDigests {
    ContentDigests {
        covers: range,
        digests: vec![(FNV1A_64.clone(), Digest::from_bytes(vec![0; 8]))],
    }
}

#[async_trait]
impl ByteStream for Spoiled {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        let Some(chunk) = self.stream.next_chunk().await? else {
            return Ok(None);
        };
        let Some(first) = self.first.take() else {
            return Ok(Some(chunk));
        };
        let mut bytes = chunk.to_vec();
        bytes[0] = first;
        Ok(Some(bytes.into()))
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        Some(&self.digests)
    }
    fn answered_by(&self) -> Option<&Url> {
        self.stream.answered_by()
    }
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
}

pub fn folder() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\downloads")
    } else {
        PathBuf::from("/downloads")
    }
}

/// A server for an engine over `protocol` and `storage`.
pub async fn server(protocol: Arc<Example>, storage: Arc<MemoryStorage>) -> Arc<ServerConfig> {
    server_with(protocol, storage, Arc::default()).await
}

/// A server whose engine keeps its request-context key in `credentials`.
pub async fn server_with(
    protocol: Arc<Example>,
    storage: Arc<MemoryStorage>,
    credentials: Arc<MemoryCredentials>,
) -> Arc<ServerConfig> {
    boot(protocol, storage, (credentials, Layers::default())).await
}

/// `server_with` for an engine that also reads `layers` over the default settings.
async fn boot(
    protocol: Arc<Example>,
    storage: Arc<MemoryStorage>,
    (credentials, layers): (Arc<MemoryCredentials>, Layers),
) -> Arc<ServerConfig> {
    let (sender, _) = broadcast::channel(1_024);
    let ports = Ports {
        state: Arc::new(MemoryState::default()),
        storage,
        protocols: vec![protocol],
        clock: Arc::new(PausedClock::default()),
        events: Arc::new(Broadcast(sender.clone())),
        net_env: Arc::new(bw_testkit::fakes::FakeNetEnv::default()),
        verifiers: vec![Arc::new(bw_testkit::fakes::FnvVerifier::default())],
        credentials,
    };
    let engine = Engine::start(ports, Settings::new(folder()), layers)
        .await
        .expect("engine starts");
    Arc::new(ServerConfig {
        token: TOKEN.into(),
        engine_version: "9.9.9".into(),
        engine,
        events: Arc::new(move || sender.subscribe()),
        shutdown: tokio::sync::watch::Sender::new(false),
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
        let protocol = Arc::new(Example::default());
        let storage = Arc::new(storage);
        let credentials = Arc::new(MemoryCredentials::default());
        let config = boot(protocol.clone(), storage.clone(), (credentials.clone(), layers)).await;
        let shutdown = config.shutdown.subscribe();
        let (client, server) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve_connection(server, config));
        Self {
            stream: client,
            next_id: 0,
            notifications: VecDeque::new(),
            protocol,
            storage,
            credentials,
            shutdown,
        }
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
        let mut peer = Self::start_with(storage, layers).await;
        let hello = peer.call("api.hello", hello(TOKEN, &[1])).await;
        assert!(hello.error.is_none(), "hello failed: {hello:?}");
        peer
    }

    pub fn serve(&self, url: &str, body: &[u8]) {
        let locator = Locator::parse(url).expect("test URL");
        self.protocol.0.serve(&locator, body.to_vec());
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

pub fn hello(token: &str, versions: &[u32]) -> Value {
    json!({ "token": token, "client": { "name": "test", "version": "0" }, "versions": versions })
}
