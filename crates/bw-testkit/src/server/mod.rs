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
mod generated;
mod link;
mod proxy;
mod records;
mod redirect;
mod respond;
mod serve;
mod sign_in;
mod tls;
mod wire;

use std::collections::{BTreeMap, HashMap, VecDeque};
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
pub use generated::Generated;
pub use link::Link;
pub use proxy::{Asked, FakeProxy, ProxyAnswer, ProxyProtocol};
pub use records::{Connections, Recorded, SourceCount};
pub use redirect::Redirect;
pub use sign_in::{Scheme, SignIn};
pub use tls::Handshake;

use self::connection::{Open, accept_loop};
use self::records::ConnectionId;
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

#[derive(Debug, Default)]
struct Shared {
    resources: HashMap<String, Resource>,
    generated: HashMap<String, Generated>,
    link: Option<Link>,
    sources: BTreeMap<String, SourceCount>,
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
        server.lock().timing = Timing::new(clock);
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

    /// Serves HTTPS with a certificate that has expired, signed by a CA
    /// that [`FaultServer::root_certificate`] gives.
    pub async fn start_expired() -> Self {
        Self::listen_tls(tls::expired()).await
    }

    /// Serves HTTPS with a certificate that names neither `localhost` nor
    /// `127.0.0.1`, signed by a CA that [`FaultServer::root_certificate`]
    /// gives.
    pub async fn start_wrong_name() -> Self {
        Self::listen_tls(tls::wrong_name()).await
    }

    /// A benchmark's server: HTTPS with TLS 1.3 alone, offering HTTP/2 only
    /// when `offers_h2`, with the link and timed faults waiting on `clock`.
    pub async fn start_bench(clock: Arc<dyn ClockPort>, offers_h2: bool) -> Self {
        let server = Self::listen_tls(tls::bench(offers_h2)).await;
        server.lock().timing = Timing::new(clock);
        server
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

    /// Serves `content` at `path`, made as it is sent, with ranges.
    pub fn serve_generated(&self, path: &str, content: Generated) {
        self.lock().generated.insert(path.to_owned(), content);
    }

    /// Sends every response body through `link`, as a server behind one
    /// link does; `None` removes it.
    pub fn shape_link(&self, link: Option<Link>) {
        self.lock().link = link;
    }

    /// What was sent for each path asked for, by path.
    pub fn sources(&self) -> BTreeMap<String, SourceCount> {
        self.lock().sources.clone()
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
