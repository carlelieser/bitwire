//! ProtocolPort adapter for HTTP/1.1 and HTTP/2 (ARCHITECTURE §7), and the
//! tracker client torrents announce through (`TrackerPort`).
//!
//! Requests send `Accept-Encoding: identity` so ranges and digests refer to
//! file bytes, and resumed ranges carry `If-Range` with the stored validator.

mod auth;
mod client;
mod dictionary;
mod digest_headers;
mod failure;
mod headers;
mod patience;
mod pools;
mod probe;
mod proxy;
mod request;
mod resolver;
mod stream;
mod tracker;
mod unchecked;

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use url::Url;

use bw_core::ids::{AdapterId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ClockPort, Probe, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};

pub use client::SetupError;
pub use resolver::{NameLookup, SystemLookup};
pub use tracker::{LookupPermit, SystemNetwork, TrackerClient, TrackerNetwork, TrackerSocket};

use crate::auth::Sessions;
use crate::client::fetch;
use crate::patience::Patience;
use crate::pools::Clients;
use crate::request::RequestPlan;
pub use rustls::pki_types::CertificateDer;

const SCHEMES: [&str; 2] = ["http", "https"];

/// Downloads over HTTP(S), sharing connections across requests. A request
/// whose server sends nothing for its read timeout, while the response or
/// the next body bytes are due, fails with a transient `network` error; the
/// timeout runs on `clock`. Certificates are checked except for the hosts
/// each request lists as insecure, whose connections are never shared with
/// checked ones. A job's credentials go only to its input's origin, once
/// the server asks for them. Each new connection goes through the proxy
/// its request's options name, unless its host bypasses it.
#[derive(Clone)]
pub struct HttpProtocol {
    clients: Arc<Clients>,
    clock: Arc<dyn ClockPort>,
    sessions: Arc<Sessions>,
}

impl HttpProtocol {
    pub fn new(clock: Arc<dyn ClockPort>) -> Result<Self, SetupError> {
        Self::trusting(Vec::new(), clock)
    }

    /// Also trusts `roots` beside the OS trust store, such as a private or
    /// test CA.
    pub fn trusting(
        roots: Vec<CertificateDer<'static>>,
        clock: Arc<dyn ClockPort>,
    ) -> Result<Self, SetupError> {
        Self::build(roots, Arc::new(SystemLookup), clock)
    }

    /// Looks names up through `lookup`, for tests alone, also trusting
    /// `roots`.
    #[cfg(feature = "test-support")]
    pub fn over(
        lookup: Arc<dyn NameLookup>,
        roots: Vec<CertificateDer<'static>>,
        clock: Arc<dyn ClockPort>,
    ) -> Result<Self, SetupError> {
        Self::build(roots, lookup, clock)
    }

    /// How many pairs of connection pools are alive, for tests: one per
    /// proxy setting still in use.
    #[cfg(feature = "test-support")]
    pub fn live_pools(&self) -> usize {
        self.clients.alive()
    }

    fn build(
        roots: Vec<CertificateDer<'static>>,
        lookup: Arc<dyn NameLookup>,
        clock: Arc<dyn ClockPort>,
    ) -> Result<Self, SetupError> {
        Ok(Self {
            clients: Arc::new(Clients::new(roots, lookup, Arc::clone(&clock))?),
            clock,
            sessions: Arc::default(),
        })
    }

    fn patience(&self, options: &RequestOptions) -> Patience {
        Patience {
            clock: Arc::clone(&self.clock),
            read_timeout: options.read_timeout,
        }
    }
}

impl fmt::Debug for HttpProtocol {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("HttpProtocol").finish_non_exhaustive()
    }
}

fn url_of(locator: &Locator) -> Result<&Url, ProtocolError> {
    match locator {
        Locator::Url(url) if SCHEMES.contains(&url.scheme()) => Ok(url),
        _ => Err(AdapterFailure::new(
            JobErrorKind::NoSource,
            Retry::ChangeSource,
            "the http adapter only fetches http and https URLs",
        )
        .into()),
    }
}

#[async_trait]
impl ProtocolPort for HttpProtocol {
    fn id(&self) -> AdapterId {
        AdapterId::new("http")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        match url_of(locator) {
            Ok(_) => Handles::Scheme,
            Err(_) => Handles::No,
        }
    }

    async fn probe(
        &self,
        source: &SourceRef,
        context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        let plan = RequestPlan {
            url: url_of(&source.locator)?,
            context,
            range: 0..1,
            validator: None,
            insecure_hosts: &options.insecure_hosts,
            source: source.id,
            sessions: &self.sessions,
        };
        let client = self.clients.for_options(&options);
        let fetched = fetch(&client, &plan, &self.patience(&options)).await?;
        let (status, headers) = (fetched.response.status(), fetched.response.headers());
        let response = probe::response(status, headers).answered_from(plan.url, &fetched.url);
        if let Some(empty) = probe::read_empty(status, headers) {
            return Ok(Probe {
                response: Some(response),
                ..empty
            });
        }
        if !status.is_success() {
            let failed = failure::from_status(&fetched.url, status, headers);
            return Err(failed.with_response(response).into());
        }
        let redirected_to = (fetched.url != *plan.url).then(|| Locator::Url(fetched.url.clone()));
        Ok(Probe {
            redirected_to,
            response: Some(response),
            ..probe::read(&fetched.url, status, headers)
        })
    }

    fn release(&self, source: SourceId) {
        self.sessions.forget(source);
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let plan = RequestPlan {
            url: url_of(&request.source.locator)?,
            context: &request.context,
            range: request.range.clone(),
            validator: request.validator.as_ref(),
            insecure_hosts: &request.options.insecure_hosts,
            source: request.source.id,
            sessions: &self.sessions,
        };
        let patience = self.patience(&request.options);
        let client = self.clients.for_options(&request.options);
        let fetched = fetch(&client, &plan, &patience).await?;
        let stream = stream::accept(&request, fetched, patience)?;
        Ok(Box::new(stream))
    }
}
