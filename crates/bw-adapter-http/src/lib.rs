//! ProtocolPort adapter for HTTP/1.1 and HTTP/2 (ARCHITECTURE §7).
//!
//! Requests send `Accept-Encoding: identity` so ranges and digests refer to
//! file bytes, and resumed ranges carry `If-Range` with the stored validator.

// An engine's stderr may be a pipe nobody reads; it says what it must through its warnings.
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

mod auth;
mod client;
mod dictionary;
mod digest_headers;
mod failure;
mod headers;
mod patience;
mod probe;
mod request;
mod resolver;
mod stream;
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

use crate::auth::Sessions;
use crate::client::{HttpClient, build_client, fetch};
use crate::patience::Patience;
use crate::request::RequestPlan;
pub use rustls::pki_types::CertificateDer;

const SCHEMES: [&str; 2] = ["http", "https"];

/// Downloads over HTTP(S), sharing connections across requests. A request
/// whose server sends nothing for its read timeout, while the response or
/// the next body bytes are due, fails with a transient `network` error; the
/// timeout runs on `clock`. Certificates are checked except for the hosts
/// each request lists as insecure, whose connections are never shared with
/// checked ones. A job's credentials go only to its input's origin, once
/// the server asks for them.
#[derive(Clone)]
pub struct HttpProtocol {
    client: HttpClient,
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
        Ok(Self {
            client: build_client(roots)?,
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
        let fetched = fetch(&self.client, &plan, &self.patience(&options)).await?;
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
        let fetched = fetch(&self.client, &plan, &patience).await?;
        let stream = stream::accept(&request, fetched, patience)?;
        Ok(Box::new(stream))
    }
}
