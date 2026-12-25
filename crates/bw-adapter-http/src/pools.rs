//! The pooled HTTP/1.1 + HTTP/2 clients, one pair per proxy setting: a
//! changed setting starts new pools, so no connection made under the old
//! one carries another request, and requests already sent finish on theirs,
//! their redirects and sign-in re-sends included. The old pools go as soon
//! as no request holds them.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Empty;
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use rustls::ClientConfig;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::CertificateDer;
use url::Url;

use bw_core::insecure_hosts::InsecureHosts;
use bw_core::ports::ClockPort;
use bw_core::proxy::{ProxySettings, Route};
use bw_core::request::RequestOptions;

use crate::client::{SetupError, tls, verifier};
use crate::proxy::Connector;
use crate::resolver::{NameLookup, Resolver};
use crate::unchecked::UncheckedChain;

type Pool = Client<HttpsConnector<Connector>, Empty<Bytes>>;

/// Two clients with a connection pool each, so a connection made without
/// checking the certificate never carries a request to a host that is not
/// listed, and the reverse; and the proxy settings they connect under.
#[derive(Clone)]
pub(crate) struct HttpClient(Arc<Pools>);

struct Pools {
    verified: Pool,
    unchecked: Pool,
    proxy: ProxySettings,
}

impl HttpClient {
    /// The client for one hop to `url`.
    pub(crate) fn for_hop(&self, insecure_hosts: &InsecureHosts, url: &Url) -> &Pool {
        if insecure_hosts.covers(url) {
            return &self.0.unchecked;
        }
        &self.0.verified
    }

    /// Whether connections for `url` go through a proxy.
    pub(crate) fn is_proxied(&self, url: &Url) -> bool {
        let route = url.host().map(|host| self.0.proxy.route_for(&host));
        matches!(route, Some(Route::Through(_)))
    }
}

/// What a pair of pools was made under.
#[derive(Clone, PartialEq, Eq)]
struct Made {
    proxy: ProxySettings,
    read_timeout: Option<Duration>,
}

/// The clients of one adapter: those of the latest proxy setting.
pub(crate) struct Clients {
    verified: ClientConfig,
    unchecked: ClientConfig,
    lookup: Arc<dyn NameLookup>,
    clock: Arc<dyn ClockPort>,
    current: Mutex<Option<(Made, HttpClient)>>,
    /// Every pair of pools built, to count those still alive.
    #[cfg(feature = "test-support")]
    built: Mutex<Vec<std::sync::Weak<Pools>>>,
}

impl Clients {
    /// Certificates are validated against the OS trust store and
    /// `extra_roots` (NFR-S1), except by the client for the hosts a
    /// request lists as insecure.
    pub(crate) fn new(
        extra_roots: Vec<CertificateDer<'static>>,
        lookup: Arc<dyn NameLookup>,
        clock: Arc<dyn ClockPort>,
    ) -> Result<Self, SetupError> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let checked: Arc<dyn ServerCertVerifier> = Arc::new(verifier(extra_roots, &provider)?);
        let unchecked = UncheckedChain::new(&provider, Arc::clone(&checked));
        Ok(Self {
            verified: tls(Arc::clone(&provider), checked)?,
            unchecked: tls(provider, Arc::new(unchecked))?,
            lookup,
            clock,
            current: Mutex::new(None),
            #[cfg(feature = "test-support")]
            built: Mutex::default(),
        })
    }

    /// The client for requests made with `options`.
    pub(crate) fn for_options(&self, options: &RequestOptions) -> HttpClient {
        let made = Made {
            proxy: options.proxy.clone(),
            read_timeout: options.read_timeout,
        };
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((kept, client)) = current.as_ref()
            && *kept == made
        {
            return client.clone();
        }
        let client = self.build(&made);
        #[cfg(feature = "test-support")]
        self.built
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Arc::downgrade(&client.0));
        *current = Some((made, client.clone()));
        client
    }

    /// How many pairs of pools are alive: the latest, and any a request
    /// still being sent holds.
    #[cfg(feature = "test-support")]
    pub(crate) fn alive(&self) -> usize {
        let built = self.built.lock().unwrap_or_else(PoisonError::into_inner);
        built.iter().filter(|pools| pools.strong_count() > 0).count()
    }

    fn build(&self, made: &Made) -> HttpClient {
        let tcp = tcp_over(Resolver::for_targets(Arc::clone(&self.lookup)));
        let proxy_tcp = tcp_over(Resolver::for_proxy(Arc::clone(&self.lookup)));
        let to_proxy = hyper_rustls::HttpsConnectorBuilder::new()
            .with_tls_config(self.verified.clone())
            .https_only()
            .enable_http1()
            .wrap_connector(proxy_tcp.clone());
        let connector = Connector {
            tcp,
            proxy_tcp,
            to_proxy,
            lookup: Arc::clone(&self.lookup),
            proxy: Arc::new(made.proxy.clone()),
            clock: Arc::clone(&self.clock),
            read_timeout: made.read_timeout,
        };
        HttpClient(Arc::new(Pools {
            verified: pool(self.verified.clone(), connector.clone()),
            unchecked: pool(self.unchecked.clone(), connector),
            proxy: made.proxy.clone(),
        }))
    }
}

/// TCP that may also carry a URI's `https` scheme, for TLS on top.
fn tcp_over(resolver: Resolver) -> HttpConnector<Resolver> {
    let mut tcp = HttpConnector::new_with_resolver(resolver);
    tcp.enforce_http(false);
    tcp
}

fn pool(tls: ClientConfig, connector: Connector) -> Pool {
    let connector = hyper_rustls::HttpsConnectorBuilder::new()
        .with_tls_config(tls)
        .https_or_http()
        .enable_http1()
        .enable_http2()
        .wrap_connector(connector);
    Client::builder(TokioExecutor::new()).build(connector)
}
