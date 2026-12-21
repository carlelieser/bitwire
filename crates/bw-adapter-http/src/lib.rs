//! ProtocolPort adapter for HTTP/1.1 and HTTP/2 (ARCHITECTURE §7).
//!
//! Requests send `Accept-Encoding: identity` so ranges and digests refer to
//! file bytes, and resumed ranges carry `If-Range` with the stored validator.

mod client;
mod failure;
mod headers;
mod probe;
mod request;
mod stream;

use async_trait::async_trait;
use url::Url;

use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, Probe, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};

pub use client::SetupError;

use crate::client::{HttpClient, build_client, fetch};
use crate::request::RequestPlan;
pub use rustls::pki_types::CertificateDer;

const SCHEMES: [&str; 2] = ["http", "https"];

/// Downloads over HTTP(S) with one shared connection pool.
#[derive(Clone, Debug)]
pub struct HttpProtocol {
    client: HttpClient,
}

impl HttpProtocol {
    pub fn new() -> Result<Self, SetupError> {
        Self::trusting(Vec::new())
    }

    /// Also trusts `roots` beside the OS trust store, such as a private or
    /// test CA.
    pub fn trusting(roots: Vec<CertificateDer<'static>>) -> Result<Self, SetupError> {
        Ok(Self {
            client: build_client(roots)?,
        })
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
        _options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        let plan = RequestPlan {
            url: url_of(&source.locator)?,
            context,
            range: 0..1,
            validator: None,
        };
        let fetched = fetch(&self.client, &plan).await?;
        let (status, headers) = (fetched.response.status(), fetched.response.headers());
        if let Some(empty) = probe::read_empty(status, headers) {
            return Ok(empty);
        }
        if !status.is_success() {
            return Err(failure::from_status(&fetched.url, status, headers).into());
        }
        Ok(probe::read(&fetched.url, status, headers))
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let plan = RequestPlan {
            url: url_of(&request.source.locator)?,
            context: &request.context,
            range: request.range.clone(),
            validator: request.validator.as_ref(),
        };
        let fetched = fetch(&self.client, &plan).await?;
        let stream = stream::accept(&request, fetched)?;
        Ok(Box::new(stream))
    }
}
