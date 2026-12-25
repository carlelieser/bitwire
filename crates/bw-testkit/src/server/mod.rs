//! An HTTP/1.1 and HTTP/2 server on `127.0.0.1`, plain or over TLS, that serves registered bodies with
//! range support and misbehaves on cue: drops, stalls, holds, wrong ranges,
//! changing ETags, 429s, corrupt bytes (ARCHITECTURE §14), and redirects.
//!
//! Faults are queued per path and each applies to one request, in order;
//! requests with no queued fault are served correctly. A rate cap slows
//! every response, and the server counts the connections and responses it
//! has open at once, so tests can check connection limits (F-2.1), and the
//! body bytes it sent, so a test can wait until they arrived. A path can
//! ask for a sign-in before it serves anything. A fake proxy tunnels to it.

mod body;
mod connection;
mod digest;
mod fault;
mod proxy;
mod redirect;
mod respond;
mod serve;
mod sign_in;
mod tls;
mod wire;

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use bw_core::ports::ClockPort;
use bytes::Bytes;
use rustls::pki_types::CertificateDer;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use url::Url;

pub use digest::DigestField;
pub use fault::{Fault, Gate};
pub use proxy::{Asked, FakeProxy, ProxyAnswer, ProxyProtocol};
pub use redirect::Redirect;
pub use sign_in::{Scheme, SignIn};
pub use tls::Handshake;

use self::connection::{Open, accept_loop};
use self::wire::Timing;
use crate::fakes::Changes;

/// A body the server serves at a path.
#[derive(Clone, Debug)]
pub struct Resource {
    pub body: Bytes,
    /// Strong ETag, quotes included, such as `"v1"`.
    pub etag: Option<String>,
    /// The digest fields every response carries.
    pub digests: Vec<DigestField>,
}

impl Resource {
    pub fn new(body: impl Into<Bytes>) -> Self {
        Self {
            body: body.into(),
            etag: Some("\"v1\"".to_owned()),
            digests: Vec::new(),
        }
    }
}

/// A request as the server received it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub method: String,
    pub version: http::Version,
    pub path: String,
    /// The query after `?`, as sent; `None` without one.
    pub query: Option<String>,
    pub range: Option<String>,
    pub if_range: Option<String>,
    /// Every request header as received, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The connection it came over: 1 for the first the server accepted.
    pub connection: u64,
}

#[derive(Clone, Copy, Debug)]
struct ConnectionId(u64);

impl Recorded {
    /// The value of the request header `name`, matched without regard to case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// What the server has had open, now and at most at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Connections {
    pub accepted: u64,
    pub open: u64,
    pub peak_open: u64,
    /// Responses still sending; over HTTP/2 several share one connection.
    pub in_flight: u64,
    pub peak_in_flight: u64,
    /// Responses waiting on the rate cap's clock before their next frame.
    pub pacing: u64,
    /// Body bytes of every response, handed to their connections so far.
    pub body_bytes: u64,
}

#[derive(Debug, Default)]
struct Shared {
    resources: HashMap<String, Resource>,
    faults: HashMap<String, VecDeque<Fault>>,
    redirects: HashMap<String, Redirect>,
    sign_ins: HashMap<String, sign_in::Guard>,
    /// `Range` headers whose next response gets a wrong content digest.
    wrong_digests: HashMap<String, Vec<String>>,
    requests: Vec<Recorded>,
    handshakes: Vec<Handshake>,
    /// Bytes per second for each response body.
    rate: Option<u64>,
    connections: Connections,
    /// Reported on every change to `connections`.
    changes: Changes,
    timing: Timing,
}

impl Shared {
    fn tally(&mut self, change: impl FnOnce(&mut Connections)) {
        change(&mut self.connections);
        self.changes.report();
    }
}

type State = Arc<Mutex<Shared>>;

/// Stops serving when dropped.
#[derive(Debug)]
pub struct FaultServer {
    addr: SocketAddr,
    root: Option<CertificateDer<'static>>,
    state: State,
    accept: JoinHandle<()>,
}

impl FaultServer {
    /// Serves plain HTTP (HTTP/1.1, or HTTP/2 with prior knowledge) on an
    /// ephemeral port; must be called inside a Tokio runtime.
    pub async fn start() -> Self {
        Self::listen(None).await
    }

    /// Like [`FaultServer::start`], with timed faults (`StallAfter`) and
    /// the rate cap waiting on `clock`. A server started with [`start`]
    /// waits on a manual clock nothing advances.
    ///
    /// [`start`]: FaultServer::start
    pub async fn start_on(clock: Arc<dyn ClockPort>) -> Self {
        let server = Self::listen(None).await;
        server.lock().timing = Timing(clock);
        server
    }

    /// Serves HTTPS, offering HTTP/2 and HTTP/1.1; clients must trust
    /// [`FaultServer::root_certificate`].
    pub async fn start_tls() -> Self {
        Self::listen_tls(tls::generate()).await
    }

    /// Like [`FaultServer::start_tls`], with `name` in the certificate too.
    pub async fn start_tls_for(name: &str) -> Self {
        Self::listen_tls(tls::generate_for(Some(name))).await
    }

    /// Serves HTTPS with a self-signed certificate for `localhost` and
    /// `127.0.0.1`, which a client checking certificates refuses.
    pub async fn start_self_signed() -> Self {
        Self::listen_tls(tls::self_signed()).await
    }

    async fn listen_tls(tls: tls::Tls) -> Self {
        let mut server = Self::listen(Some(tls.acceptor)).await;
        server.root = Some(tls.root);
        server
    }

    async fn listen(tls: Option<TlsAcceptor>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind fault server");
        let addr = listener.local_addr().expect("fault server address");
        let state = State::default();
        let accept = tokio::spawn(accept_loop(listener, tls, Arc::clone(&state)));
        Self {
            addr,
            root: None,
            state,
            accept,
        }
    }

    /// The CA that signed the HTTPS certificate, or the self-signed
    /// certificate itself; `None` for plain HTTP.
    pub fn root_certificate(&self) -> Option<CertificateDer<'static>> {
        self.root.clone()
    }

    pub fn url(&self, path: &str) -> Url {
        let scheme = if self.root.is_some() { "https" } else { "http" };
        Url::parse(&format!("{scheme}://{}{path}", self.addr)).expect("valid fault server URL")
    }

    pub fn serve(&self, path: &str, resource: Resource) {
        self.lock().resources.insert(path.to_owned(), resource);
    }

    /// Answers every request for `path` with `redirect`, ahead of any
    /// resource served there. Each server is its own origin, so a redirect
    /// to another server's URL crosses origins.
    pub fn redirect(&self, path: &str, redirect: Redirect) {
        self.lock().redirects.insert(path.to_owned(), redirect);
    }

    /// Answers requests for `path` that do not sign in as `sign_in` takes
    /// with `401` and its challenges, ahead of any redirect or resource;
    /// such a request takes no queued fault. Protecting the path again
    /// replaces its sign-in and starts its nonces over.
    pub fn protect(&self, path: &str, sign_in: SignIn) {
        let guard = sign_in::Guard::new(sign_in);
        self.lock().sign_ins.insert(path.to_owned(), guard);
    }

    /// Queues `fault` for the next request to `path` that has none queued before it.
    pub fn inject(&self, path: &str, fault: Fault) {
        self.lock()
            .faults
            .entry(path.to_owned())
            .or_default()
            .push_back(fault);
    }

    /// Sends a wrong `Content-Digest` and `Content-MD5` once, with the next
    /// response to a request for `path` whose `Range` header is `range`,
    /// such as `bytes=0-1023`; the bytes are right.
    pub fn wrong_content_digest(&self, path: &str, range: &str) {
        self.lock()
            .wrong_digests
            .entry(path.to_owned())
            .or_default()
            .push(range.to_owned());
    }

    /// Every TLS handshake so far, in order.
    pub fn handshakes(&self) -> Vec<Handshake> {
        self.lock().handshakes.clone()
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.lock().requests.clone()
    }

    /// Caps every response body to `bytes_per_second`, as a server that
    /// limits each connection does; `None` removes the cap.
    pub fn limit_rate(&self, bytes_per_second: Option<u64>) {
        self.lock().rate = bytes_per_second;
    }

    pub fn connections(&self) -> Connections {
        self.lock().connections
    }

    /// Sees every change to [`FaultServer::connections`] after this call.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.lock().changes.subscribe()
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
