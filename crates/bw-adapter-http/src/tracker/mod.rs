//! `TrackerPort` over HTTP(S) and UDP (FEATURES F-2.10, ADR-0007): the
//! engine's own tracker client, so a torrent's announces follow the TLS
//! rules of every request and reach only public trackers.

mod guard;
mod http;
mod udp;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ports::{ClockPort, TrackerPort};
use bw_core::torrent::announce::{Announce, AnnounceReply, TrackerError, TrackerErrorKind};
use rustls::pki_types::CertificateDer;
use url::Url;

pub use guard::Reach;

use crate::client::{Pool, SetupError, build_checked};
use crate::resolver::Resolver;

/// How long one HTTP announce may take, redirects included.
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

/// Announces torrents to their trackers. HTTPS certificates are always
/// checked; UDP needs no certificate. Timeouts run on `clock`.
#[derive(Clone)]
pub struct TrackerClient {
    pool: Pool,
    clock: Arc<dyn ClockPort>,
    reach: Reach,
}

impl TrackerClient {
    /// Reaches public trackers only, trusting the OS trust store.
    pub fn new(clock: Arc<dyn ClockPort>) -> Result<Self, SetupError> {
        Self::trusting(Vec::new(), clock, Reach::Public)
    }

    /// Also trusts `roots`, and reaches the trackers `reach` allows.
    pub fn trusting(
        roots: Vec<CertificateDer<'static>>,
        clock: Arc<dyn ClockPort>,
        reach: Reach,
    ) -> Result<Self, SetupError> {
        Ok(Self {
            pool: build_checked(roots, Resolver::reaching(reach))?,
            clock,
            reach,
        })
    }
}

impl fmt::Debug for TrackerClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TrackerClient")
            .field("reach", &self.reach)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl TrackerPort for TrackerClient {
    async fn announce(&self, tracker: &Url, announce: &Announce) -> Result<AnnounceReply, TrackerError> {
        self.reach.check_literal(tracker)?;
        match tracker.scheme() {
            "http" | "https" => {
                let exchange = http::announce(self, tracker, announce);
                tokio::select! {
                    biased;
                    reply = exchange => reply,
                    () = self.clock.sleep(HTTP_TIMEOUT) => Err(unreachable("the tracker sent nothing in time")),
                }
            }
            "udp" => udp::announce(self, tracker, announce).await,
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
