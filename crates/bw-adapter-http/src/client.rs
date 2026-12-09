//! The pooled HTTP/1.1 + HTTP/2 client and redirect following.

use std::fmt;
use std::sync::Arc;

use bytes::Bytes;
use http::{Response, StatusCode, header};
use http_body_util::Empty;
use hyper::body::Incoming;
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use rustls_platform_verifier::BuilderVerifierExt;
use url::Url;

use bw_core::ports::AdapterFailure;

use crate::failure;
use crate::request::{RequestPlan, build};

const MAX_REDIRECTS: usize = 10;

pub(crate) type HttpClient = Client<HttpsConnector<HttpConnector>, Empty<Bytes>>;

/// The client could not be built, such as when the OS trust store is unreadable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupError(String);

impl fmt::Display for SetupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "HTTP client setup failed: {}", self.0)
    }
}

impl std::error::Error for SetupError {}

/// A client that validates certificates against the OS trust store (NFR-S1).
/// `ring` rather than `aws-lc-rs`: aws-lc's OpenSSL license is outside the
/// allow list in `deny.toml`.
#[expect(deprecated, reason = "ring has no post-quantum key exchange; see deny.toml")]
pub(crate) fn build_client() -> Result<HttpClient, SetupError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| SetupError(error.to_string()))?
        .with_platform_verifier()
        .map_err(|error| SetupError(error.to_string()))?
        .with_no_client_auth();
    let connector = hyper_rustls::HttpsConnectorBuilder::new()
        .with_tls_config(tls)
        .https_or_http()
        .enable_http1()
        .enable_http2()
        .build();
    Ok(Client::builder(TokioExecutor::new()).build(connector))
}

/// A response and the URL it came from after redirects.
pub(crate) struct Fetched {
    pub response: Response<Incoming>,
    pub url: Url,
}

/// Sends `plan`, following up to ten redirects.
pub(crate) async fn fetch(client: &HttpClient, plan: &RequestPlan<'_>) -> Result<Fetched, AdapterFailure> {
    let mut url = plan.url.clone();
    for _ in 0..=MAX_REDIRECTS {
        let request = build(plan, &url)?;
        let response = client
            .request(request)
            .await
            .map_err(|error| failure::from_transport(&url, &error))?;
        match redirect_target(&url, &response) {
            Some(next) => url = next,
            None => return Ok(Fetched { response, url }),
        }
    }
    Err(failure::too_many_redirects(plan.url))
}

fn redirect_target(current: &Url, response: &Response<Incoming>) -> Option<Url> {
    let is_redirect = matches!(
        response.status(),
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    );
    if !is_redirect {
        return None;
    }
    let location = response.headers().get(header::LOCATION)?.to_str().ok()?;
    current.join(location).ok()
}
