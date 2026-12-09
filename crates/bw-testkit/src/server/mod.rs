//! An HTTP/1.1 server on `127.0.0.1` that serves registered bodies with
//! range support and misbehaves on cue: drops, stalls, wrong ranges,
//! changing ETags, 429s, corrupt bytes (ARCHITECTURE §14).
//!
//! Faults are queued per path and each applies to one request, in order;
//! requests with no queued fault are served correctly.

mod fault;
mod respond;

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use url::Url;

pub use fault::Fault;

/// A body the server serves at a path.
#[derive(Clone, Debug)]
pub struct Resource {
    pub body: Bytes,
    /// Strong ETag, quotes included, such as `"v1"`.
    pub etag: Option<String>,
}

impl Resource {
    pub fn new(body: impl Into<Bytes>) -> Self {
        Self {
            body: body.into(),
            etag: Some("\"v1\"".to_owned()),
        }
    }
}

/// A request as the server received it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub range: Option<String>,
    pub if_range: Option<String>,
}

#[derive(Debug, Default)]
struct Shared {
    resources: HashMap<String, Resource>,
    faults: HashMap<String, VecDeque<Fault>>,
    requests: Vec<Recorded>,
}

type State = Arc<Mutex<Shared>>;

/// Stops serving when dropped.
#[derive(Debug)]
pub struct FaultServer {
    addr: SocketAddr,
    state: State,
    accept: JoinHandle<()>,
}

impl FaultServer {
    /// Binds an ephemeral port; must be called inside a Tokio runtime.
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind fault server");
        let addr = listener.local_addr().expect("fault server address");
        let state = State::default();
        let accept = tokio::spawn(accept_loop(listener, Arc::clone(&state)));
        Self { addr, state, accept }
    }

    pub fn url(&self, path: &str) -> Url {
        Url::parse(&format!("http://{}{path}", self.addr)).expect("valid fault server URL")
    }

    pub fn serve(&self, path: &str, resource: Resource) {
        self.lock().resources.insert(path.to_owned(), resource);
    }

    /// Queues `fault` for the next request to `path` that has none queued before it.
    pub fn inject(&self, path: &str, fault: Fault) {
        self.lock()
            .faults
            .entry(path.to_owned())
            .or_default()
            .push_back(fault);
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.lock().requests.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.state.lock().expect("fault server lock")
    }
}

impl Drop for FaultServer {
    fn drop(&mut self) {
        self.accept.abort();
    }
}

async fn accept_loop(listener: TcpListener, state: State) {
    while let Ok((stream, _)) = listener.accept().await {
        let state = Arc::clone(&state);
        tokio::spawn(async move {
            let service = service_fn(move |request| respond::respond(Arc::clone(&state), request));
            // A dropped connection is a fault this server injects on purpose.
            let _ = http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}
