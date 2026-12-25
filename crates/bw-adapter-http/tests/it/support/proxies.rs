//! A source behind a fake proxy, and name lookups that record each name.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bw_adapter_http::{HttpProtocol, NameLookup};
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ByteStream, ClockPort, ProtocolPort};
use bw_core::proxy::{Bypass, ManualProxy, ProxyKind, ProxySettings, ProxyUse};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_runtime::TokioClock;
use bw_testkit::server::{FakeProxy, FaultServer, ProxyAnswer, ProxyProtocol};
use url::{Host, Url};

use super::{BODY, PATH, failure, serving};

/// A name no system resolves: only [`Lookups`] knows it.
pub const TARGET: &str = "files.example";

/// A name [`Lookups`] answers with `::` alone.
pub const UNSPECIFIED_NAME: &str = "unspecified.example";

/// A name [`Lookups`] answers with `0.0.0.0`, then [`PUBLIC`].
pub const MIXED_NAME: &str = "mixed.example";

/// An address on no network a test reaches (RFC 5737).
pub const PUBLIC: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);

/// Knows [`TARGET`] and `localhost` as `127.0.0.1`, the names under
/// `localhost` as [`PUBLIC`], as a resolver that should not be asked
/// might, [`UNSPECIFIED_NAME`] as `::` and [`MIXED_NAME`] as `0.0.0.0`
/// and [`PUBLIC`]; no other name. Records every name it is asked for.
#[derive(Debug, Default)]
pub struct Lookups {
    asked: Mutex<Vec<String>>,
}

impl Lookups {
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("lookups lock").clone()
    }
}

#[async_trait]
impl NameLookup for Lookups {
    async fn lookup(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        self.asked.lock().expect("lookups lock").push(host.to_owned());
        if host == TARGET || host == "localhost" {
            return Ok(vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]);
        }
        if host == UNSPECIFIED_NAME {
            return Ok(vec![IpAddr::V6(Ipv6Addr::UNSPECIFIED)]);
        }
        if host == MIXED_NAME {
            return Ok(vec![IpAddr::V4(Ipv4Addr::UNSPECIFIED), IpAddr::V4(PUBLIC)]);
        }
        if host.ends_with(".localhost") {
            return Ok(vec![IpAddr::V4(PUBLIC)]);
        }
        Err(io::ErrorKind::NotFound.into())
    }
}

/// How the source is served.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Serving {
    Http,
    /// HTTPS with a certificate for [`TARGET`] the adapter trusts.
    Https,
    /// HTTPS with a self-signed certificate no client trusts.
    SelfSigned,
}

/// What [`Through::with`] starts.
pub struct Setup {
    pub protocol: ProxyProtocol,
    pub answer: ProxyAnswer,
    pub serving: Serving,
    /// Whether the adapter trusts the CA of an `https` proxy.
    pub trusts_proxy: bool,
    pub clock: Arc<dyn ClockPort>,
}

impl Setup {
    pub fn new(protocol: ProxyProtocol, answer: ProxyAnswer) -> Self {
        Self {
            protocol,
            answer,
            serving: Serving::Http,
            trusts_proxy: true,
            clock: Arc::new(TokioClock),
        }
    }
}

/// [`BODY`] on a server reached as [`TARGET`], a proxy that tunnels to it,
/// and an adapter that looks names up through [`Lookups`].
pub struct Through {
    pub server: FaultServer,
    pub proxy: FakeProxy,
    pub lookups: Arc<Lookups>,
    pub http: HttpProtocol,
    scheme: &'static str,
}

impl Through {
    pub async fn start(protocol: ProxyProtocol, answer: ProxyAnswer) -> Self {
        Self::with(Setup::new(protocol, answer)).await
    }

    pub async fn with(setup: Setup) -> Self {
        let server = serving(match setup.serving {
            Serving::Http => FaultServer::start().await,
            Serving::Https => FaultServer::start_tls_for(TARGET).await,
            Serving::SelfSigned => FaultServer::start_self_signed().await,
        })
        .await;
        let upstream = format!("127.0.0.1:{}", port_of(&server))
            .parse()
            .expect("address");
        let proxy = FakeProxy::start(setup.protocol, upstream, setup.answer).await;
        let lookups = Arc::new(Lookups::default());
        let mut roots = Vec::new();
        if setup.serving == Serving::Https {
            roots.extend(server.root_certificate());
        }
        if setup.trusts_proxy {
            roots.extend(proxy.root_certificate());
        }
        let http = HttpProtocol::over(lookups.clone(), roots, setup.clock).expect("client builds");
        let scheme = if setup.serving == Serving::Http {
            "http"
        } else {
            "https"
        };
        Self {
            server,
            proxy,
            lookups,
            http,
            scheme,
        }
    }

    /// The proxy as a manual proxy of `kind`, with remote DNS.
    pub fn manual(&self, kind: ProxyKind) -> ProxySettings {
        ProxySettings {
            using: ProxyUse::Manual(ManualProxy {
                kind,
                host: Host::Ipv4(Ipv4Addr::LOCALHOST),
                port: self.proxy.address().port(),
                remote_dns: true,
            }),
            bypass: Bypass::default(),
        }
    }

    /// The source as [`TARGET`] names it.
    pub fn target(&self) -> Url {
        self.target_as(TARGET)
    }

    /// The source as `host` names it, such as an address in brackets.
    pub fn target_as(&self, host: &str) -> Url {
        let url = format!("{}://{host}:{}{PATH}", self.scheme, port_of(&self.server));
        Url::parse(&url).expect("URL")
    }

    pub fn request(&self, url: Url, proxy: ProxySettings, read_timeout: Option<Duration>) -> RangeRequest {
        let options = RequestOptions {
            read_timeout,
            proxy,
            ..RequestOptions::default()
        };
        request_for(url, options)
    }

    /// The whole body of `url`, through `proxy` unless it is bypassed.
    pub async fn download(&self, url: Url, proxy: ProxySettings) -> Result<Vec<u8>, AdapterFailure> {
        let options = RequestOptions {
            proxy,
            ..RequestOptions::default()
        };
        self.download_with(url, options).await
    }

    pub async fn download_with(&self, url: Url, options: RequestOptions) -> Result<Vec<u8>, AdapterFailure> {
        let stream = self.open(url, options).await?;
        read_all(stream).await
    }

    pub async fn open(
        &self,
        url: Url,
        options: RequestOptions,
    ) -> Result<Box<dyn ByteStream>, AdapterFailure> {
        self.http.open(request_for(url, options)).await.map_err(failure)
    }
}

/// The rest of `stream`'s bytes.
pub async fn read_all(mut stream: Box<dyn ByteStream>) -> Result<Vec<u8>, AdapterFailure> {
    let mut body = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.map_err(failure)? {
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn request_for(url: Url, options: RequestOptions) -> RangeRequest {
    RangeRequest {
        source: SourceRef {
            id: SourceId::from_parts(1, 1),
            resource: ResourceId::from_parts(1, 2),
            locator: Locator::Url(url),
            state: None,
        },
        context: RequestContext::default(),
        options,
        range: 0..BODY.len() as u64,
        validator: None,
    }
}

fn port_of(server: &FaultServer) -> u16 {
    server.url(PATH).port().expect("the server's port")
}
