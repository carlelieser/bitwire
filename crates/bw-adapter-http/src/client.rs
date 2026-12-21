//! The pooled HTTP/1.1 + HTTP/2 clients and redirect following.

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
use rustls::client::danger::ServerCertVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::CertificateDer;
use rustls_platform_verifier::Verifier;
use url::Url;

use bw_core::ports::AdapterFailure;

use crate::failure;
use crate::patience::Patience;
use crate::request::{RequestPlan, build};
use crate::resolver::Resolver;
use crate::unchecked::UncheckedChain;

const MAX_REDIRECTS: usize = 10;

type Pool = Client<HttpsConnector<HttpConnector<Resolver>>, Empty<Bytes>>;

/// Two clients with a connection pool each, so a connection made without
/// checking the certificate never carries a request to a host that is not
/// listed, and the reverse.
#[derive(Clone)]
pub(crate) struct HttpClient {
    verified: Pool,
    unchecked: Pool,
}

impl HttpClient {
    /// The client for one hop to `url`.
    fn for_hop(&self, plan: &RequestPlan<'_>, url: &Url) -> &Pool {
        if plan.insecure_hosts.covers(url) {
            return &self.unchecked;
        }
        &self.verified
    }
}

/// The client could not be built, such as when the OS trust store is unreadable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupError(String);

impl fmt::Display for SetupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "HTTP client setup failed: {}", self.0)
    }
}

impl std::error::Error for SetupError {}

fn setup(error: rustls::Error) -> SetupError {
    SetupError(error.to_string())
}

/// A client that validates certificates against the OS trust store and
/// `extra_roots` (NFR-S1), and one for the hosts a request lists as
/// insecure.
pub(crate) fn build_client(extra_roots: Vec<CertificateDer<'static>>) -> Result<HttpClient, SetupError> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = Verifier::new_with_extra_roots(extra_roots, Arc::clone(&provider)).map_err(setup)?;
    let unchecked = UncheckedChain::new(&provider);
    Ok(HttpClient {
        verified: pool(Arc::clone(&provider), Arc::new(verifier))?,
        unchecked: pool(provider, Arc::new(unchecked))?,
    })
}

fn pool(provider: Arc<CryptoProvider>, verifier: Arc<dyn ServerCertVerifier>) -> Result<Pool, SetupError> {
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(setup)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let mut http = HttpConnector::new_with_resolver(Resolver::new());
    http.enforce_http(false);
    let connector = hyper_rustls::HttpsConnectorBuilder::new()
        .with_tls_config(tls)
        .https_or_http()
        .enable_http1()
        .enable_http2()
        .wrap_connector(http);
    Ok(Client::builder(TokioExecutor::new()).build(connector))
}

/// A response and the URL it came from after redirects.
pub(crate) struct Fetched {
    pub response: Response<Incoming>,
    pub url: Url,
}

/// Sends `plan`, following up to ten redirects, each waiting for its
/// response as long as `patience` allows. Each hop checks the certificate
/// unless its own host is listed as insecure.
pub(crate) async fn fetch(
    client: &HttpClient,
    plan: &RequestPlan<'_>,
    patience: &Patience,
) -> Result<Fetched, AdapterFailure> {
    let mut url = plan.url.clone();
    for _ in 0..=MAX_REDIRECTS {
        let request = build(plan, &url)?;
        let response = patience
            .wait(&url, client.for_hop(plan, &url).request(request))
            .await?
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
