//! An HTTP/1.1 and HTTP/2 server on `127.0.0.1` that misbehaves on cue.
//! Faults are queued per path and each applies to one request, in order;
//! requests with no queued fault are served correctly.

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchCert {
    Normal,
    Expired,
    SelfSigned,
    WrongName,
}

#[derive(Clone, Debug)]
pub struct Resource {
    pub body: Bytes,
    /// Strong ETag, quotes included, such as `"v1"`.
    pub etag: Option<String>,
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
    wrong_digests: HashMap<String, Vec<String>>,
    requests: Vec<Recorded>,
    handshakes: Vec<Handshake>,
    rate: Option<u64>,
    connections: Connections,
    changes: Changes,
    timing: Timing,
    corrupt_generated: bool,
    drop_after: Option<u64>,
    always_429: bool,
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

    /// Timed faults and the rate cap wait on `clock`.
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

    pub async fn start_tls_for(name: &str) -> Self {
        Self::listen_tls(tls::generate_for(Some(name))).await
    }

    pub async fn start_self_signed() -> Self {
        Self::listen_tls(tls::self_signed()).await
    }

    pub async fn start_expired() -> Self {
        Self::listen_tls(tls::expired()).await
    }

    pub async fn start_wrong_name() -> Self {
        Self::listen_tls(tls::wrong_name()).await
    }

    pub async fn start_bench(clock: Arc<dyn ClockPort>, offers_h2: bool) -> Self {
        Self::start_bench_cert(clock, offers_h2, BenchCert::Normal).await
    }

    pub async fn start_bench_cert(
        clock: Arc<dyn ClockPort>,
        offers_h2: bool,
        cert: BenchCert,
    ) -> Self {
        let server = Self::listen_tls(tls::bench_cert(offers_h2, cert)).await;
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

    /// Each server is its own origin, so a redirect to another server's URL
    /// crosses origins.
    pub fn redirect(&self, path: &str, redirect: Redirect) {
        self.lock().redirects.insert(path.to_owned(), redirect);
    }

    /// A request turned away takes no queued fault. Protecting the path again
    /// replaces its sign-in and starts its nonces over.
    pub fn protect(&self, path: &str, sign_in: SignIn) {
        let guard = sign_in::Guard::new(sign_in);
        self.lock().sign_ins.insert(path.to_owned(), guard);
    }

    pub fn inject(&self, path: &str, fault: Fault) {
        self.lock()
            .faults
            .entry(path.to_owned())
            .or_default()
            .push_back(fault);
    }

    /// The bytes are right; only the digests are wrong.
    pub fn wrong_content_digest(&self, path: &str, range: &str) {
        self.lock()
            .wrong_digests
            .entry(path.to_owned())
            .or_default()
            .push(range.to_owned());
    }

    pub fn handshakes(&self) -> Vec<Handshake> {
        self.lock().handshakes.clone()
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.lock().requests.clone()
    }

    pub fn limit_rate(&self, bytes_per_second: Option<u64>) {
        self.lock().rate = bytes_per_second;
    }

    pub fn serve_generated(&self, path: &str, content: Generated) {
        self.lock().generated.insert(path.to_owned(), content);
    }

    pub fn shape_link(&self, link: Option<Link>) {
        self.lock().link = link;
    }

    pub fn set_corrupt_generated(&self, corrupt: bool) {
        self.lock().corrupt_generated = corrupt;
    }

    pub fn set_drop_after(&self, drop_after: Option<u64>) {
        self.lock().drop_after = drop_after;
    }

    pub fn set_always_429(&self, always_429: bool) {
        self.lock().always_429 = always_429;
    }

    pub fn sources(&self) -> BTreeMap<String, SourceCount> {
        self.lock().sources.clone()
    }

    pub fn connections(&self) -> Connections {
        self.lock().connections
    }

    /// Waits until at least `at_least` connections have been accepted,
    /// returning as soon as the count is seen rather than after a delay.
    pub async fn wait_for_accepted(&self, at_least: u64) {
        let mut changes = self.changes();
        loop {
            if self.connections().accepted >= at_least {
                return;
            }
            changes.changed().await.expect("fault server lives");
        }
    }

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
