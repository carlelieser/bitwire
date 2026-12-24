//! The pooled HTTP/1.1 + HTTP/2 clients and redirect following.

use std::fmt;
use std::sync::Arc;

use bytes::Bytes;
use http::{HeaderValue, Response, StatusCode, header};
use http_body_util::Empty;
use hyper::body::Incoming;
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use rustls::ClientConfig;
use rustls::client::danger::ServerCertVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::CertificateDer;
use rustls_platform_verifier::Verifier;
use url::Url;

use bw_core::ports::AdapterFailure;
use bw_core::response::ProbeResponse;
use bw_core::text_bounds;

use crate::auth::{self, Tried};
use crate::failure;
use crate::patience::Patience;
use crate::probe;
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

/// TLS that always checks certificates, against the OS trust store and
/// `extra_roots`.
pub(crate) fn checked_tls(extra_roots: Vec<CertificateDer<'static>>) -> Result<ClientConfig, SetupError> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = Verifier::new_with_extra_roots(extra_roots, Arc::clone(&provider)).map_err(setup)?;
    tls(provider, Arc::new(verifier))
}

fn tls(
    provider: Arc<CryptoProvider>,
    verifier: Arc<dyn ServerCertVerifier>,
) -> Result<ClientConfig, SetupError> {
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(setup)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth())
}

fn pool(provider: Arc<CryptoProvider>, verifier: Arc<dyn ServerCertVerifier>) -> Result<Pool, SetupError> {
    let tls = tls(provider, verifier)?;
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
/// response as long as `patience` allows and signing in when its server
/// asks and may have the job's credentials. Each hop checks the
/// certificate unless its own host is listed as insecure.
pub(crate) async fn fetch(
    client: &HttpClient,
    plan: &RequestPlan<'_>,
    patience: &Patience,
) -> Result<Fetched, AdapterFailure> {
    let exchange = Exchange {
        client,
        plan,
        patience,
    };
    let mut url = plan.url.clone();
    for _ in 0..=MAX_REDIRECTS {
        text_bounds::check_host(&url).map_err(|_| failure::host_too_long())?;
        let response = exchange.send_signed(&url).await?;
        match redirect_target(&url, &response) {
            Some(next) => url = next,
            None => return Ok(Fetched { response, url }),
        }
    }
    Err(failure::too_many_redirects(plan.url))
}

/// One fetch of a plan, hop by hop.
struct Exchange<'a> {
    client: &'a HttpClient,
    plan: &'a RequestPlan<'a>,
    patience: &'a Patience,
}

impl Exchange<'_> {
    /// Sends to `url`, answering a `401` with the job's credentials until
    /// the server takes them, refuses them, or they may not go there. A
    /// `407` comes from a proxy, which they never go to.
    async fn send_signed(&self, url: &Url) -> Result<Response<Incoming>, AdapterFailure> {
        let mut authorization = auth::remembered(self.plan, url)?;
        let mut tried = Tried::Remembered;
        loop {
            let response = self.send(url, authorization.as_ref()).await?;
            match response.status() {
                StatusCode::UNAUTHORIZED => {}
                StatusCode::PROXY_AUTHENTICATION_REQUIRED => {
                    return Err(auth::proxy_failure(url).with_response(answered(self.plan, url, &response)));
                }
                _ => return Ok(response),
            }
            let (answer, next) = auth::answer(self.plan, url, response.headers(), tried)
                .map_err(|failure| failure.with_response(answered(self.plan, url, &response)))?;
            authorization = Some(answer);
            tried = next;
        }
    }

    async fn send(
        &self,
        url: &Url,
        authorization: Option<&HeaderValue>,
    ) -> Result<Response<Incoming>, AdapterFailure> {
        let request = build(self.plan, url, authorization)?;
        let pool = self.client.for_hop(self.plan, url);
        self.patience
            .wait(url, pool.request(request))
            .await?
            .map_err(|error| failure::from_transport(url, &error))
    }
}

fn answered(plan: &RequestPlan<'_>, url: &Url, response: &Response<Incoming>) -> ProbeResponse {
    probe::response(response.status(), response.headers()).answered_from(plan.url, url)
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
