//! The engine's own tracker client, so a torrent's announces check every
//! certificate and reach only public trackers.

mod connector;
mod guard;
mod http;
mod network;
mod udp;

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::{ClockPort, TrackerPort};
use bw_core::torrent::announce::{self, Announce, AnnounceReply, TrackerError, TrackerErrorKind};
use bytes::Bytes;
use http_body_util::Empty;
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use rustls::pki_types::CertificateDer;
use url::Url;

pub use network::{LookupPermit, SystemNetwork, TrackerNetwork, TrackerSocket};

use crate::client::{SetupError, checked_tls};
use connector::Connector;
use guard::Guard;

/// How long one announce may take, its name lookup, redirects, and UDP
/// retries included, so a few dead trackers cannot hold the engine's
/// announces for minutes (libtorrent's `tracker_completion_timeout`).
const ANNOUNCE_DEADLINE: Duration = Duration::from_secs(30);

type Pool = Client<HttpsConnector<Connector>, Empty<Bytes>>;

/// HTTPS certificates are always checked, whatever `tls.insecure_hosts` lists.
#[derive(Clone)]
pub struct TrackerClient {
    pool: Pool,
    clock: Arc<dyn ClockPort>,
    guard: Guard,
    connections: Arc<Mutex<HashMap<SocketAddr, (u64, Instant)>>>,
}

impl TrackerClient {
    pub fn new(clock: Arc<dyn ClockPort>) -> Result<Self, SetupError> {
        Self::build(Arc::new(SystemNetwork), Vec::new(), clock)
    }

    /// For tests alone: a release build has no way to trust other roots.
    #[cfg(feature = "test-support")]
    pub fn over(
        network: Arc<dyn TrackerNetwork>,
        roots: Vec<CertificateDer<'static>>,
        clock: Arc<dyn ClockPort>,
    ) -> Result<Self, SetupError> {
        Self::build(network, roots, clock)
    }

    fn build(
        network: Arc<dyn TrackerNetwork>,
        roots: Vec<CertificateDer<'static>>,
        clock: Arc<dyn ClockPort>,
    ) -> Result<Self, SetupError> {
        let guard = Guard::new(network);
        let connector = hyper_rustls::HttpsConnectorBuilder::new()
            .with_tls_config(checked_tls(roots)?)
            .https_or_http()
            .enable_http1()
            .enable_http2()
            .wrap_connector(Connector(guard.clone()));
        Ok(Self {
            pool: Client::builder(TokioExecutor::new()).build(connector),
            clock,
            guard,
            connections: Arc::default(),
        })
    }

    fn connection(&self, tracker: SocketAddr) -> Option<u64> {
        let now = self.clock.now();
        let kept = self.connections.lock().unwrap_or_else(PoisonError::into_inner);
        let (id, since) = kept.get(&tracker)?;
        (now.duration_since(*since) < announce::udp::CONNECTION_LIFETIME).then_some(*id)
    }

    fn keep_connection(&self, tracker: SocketAddr, id: u64) {
        let now = self.clock.now();
        let mut kept = self.connections.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|_, (_, since)| now.duration_since(*since) < announce::udp::CONNECTION_LIFETIME);
        kept.insert(tracker, (id, now));
    }

    async fn within<T>(
        &self,
        limit: Duration,
        work: impl Future<Output = Result<T, TrackerError>>,
    ) -> Result<T, TrackerError> {
        tokio::select! {
            biased;
            done = work => done,
            () = self.clock.sleep(limit) => Err(unreachable("the tracker sent nothing in time")),
        }
    }
}

impl fmt::Debug for TrackerClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TrackerClient").finish_non_exhaustive()
    }
}

#[async_trait]
impl TrackerPort for TrackerClient {
    async fn announce(&self, tracker: &Url, announce: &Announce) -> Result<AnnounceReply, TrackerError> {
        guard::check(tracker)?;
        match tracker.scheme() {
            "http" | "https" => {
                let work = http::announce(self, tracker, announce);
                self.within(ANNOUNCE_DEADLINE, work).await
            }
            "udp" => {
                let work = udp::announce(self, tracker, announce);
                self.within(ANNOUNCE_DEADLINE, work).await
            }
            _ => Err(TrackerError::new(
                TrackerErrorKind::Unsupported,
                "only http, https, and udp trackers are announced to",
            )),
        }
    }
}

fn unreachable(message: impl Into<String>) -> TrackerError {
    TrackerError::new(TrackerErrorKind::Unreachable, message)
}
