//! Sending a request: redirect following and sign-ins, over the pools
//! of [`crate::pools`].

use std::fmt;
use std::sync::Arc;

use http::{HeaderValue, Response, StatusCode, header};
use hyper::body::Incoming;
use hyper_util::client::legacy::connect::capture_connection;
use rustls::ClientConfig;
use rustls::client::danger::ServerCertVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::CertificateDer;
use rustls_platform_verifier::Verifier;
use url::Url;

use bw_core::locator::names_unspecified_address;
use bw_core::ports::AdapterFailure;
use bw_core::response::ProbeResponse;
use bw_core::text_bounds;

use crate::auth::{self, Tried};
use crate::failure;
use crate::patience::Patience;
use crate::pools::HttpClient;
use crate::probe;
use crate::request::{RequestPlan, build};

const MAX_REDIRECTS: usize = 10;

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

/// The verifier that checks certificates against the OS trust store and
/// `extra_roots` (NFR-S1).
pub(crate) fn verifier(
    extra_roots: Vec<CertificateDer<'static>>,
    provider: &Arc<CryptoProvider>,
) -> Result<Verifier, SetupError> {
    Verifier::new_with_extra_roots(extra_roots, Arc::clone(provider)).map_err(setup)
}

/// TLS that always checks certificates, against the OS trust store and
/// `extra_roots`.
pub(crate) fn checked_tls(extra_roots: Vec<CertificateDer<'static>>) -> Result<ClientConfig, SetupError> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = verifier(extra_roots, &provider)?;
    tls(provider, Arc::new(verifier))
}

pub(crate) fn tls(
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

/// A response and the URL it came from after redirects.
pub(crate) struct Fetched {
    pub response: Response<Incoming>,
    pub url: Url,
}

/// Sends `plan`, following up to ten redirects, each waiting for its
/// response as long as `patience` allows and signing in when its server
/// asks and may have the job's credentials. Each hop checks the
/// certificate unless its own host is listed as insecure, and a hop to an
/// unspecified address is refused before it connects (A-141).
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
        if names_unspecified_address(&url) {
            return Err(failure::unspecified_address(&url));
        }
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

    /// A wait that runs out before the connection is made is the proxy's
    /// when the connection goes through one, whichever bound runs out
    /// first.
    async fn send(
        &self,
        url: &Url,
        authorization: Option<&HeaderValue>,
    ) -> Result<Response<Incoming>, AdapterFailure> {
        let mut request = build(self.plan, url, authorization)?;
        let connection = capture_connection(&mut request);
        let pool = self.client.for_hop(self.plan.insecure_hosts, url);
        let answered = self.patience.wait(url, pool.request(request)).await;
        let answered = answered.map_err(|silent| {
            let is_connecting = connection.connection_metadata().is_none();
            match self.patience.read_timeout {
                Some(timeout) if is_connecting && self.client.is_proxied(url) => {
                    failure::silent_proxy(url, timeout)
                }
                _ => silent,
            }
        })?;
        answered.map_err(|error| failure::from_transport(url, &error))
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
