//! A source behind a fake proxy, and name lookups that record each name.

use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bw_adapter_http::{HttpProtocol, NameLookup};
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ClockPort, ProtocolPort};
use bw_core::proxy::{Bypass, ManualProxy, ProxyKind, ProxySettings, ProxyUse};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_runtime::TokioClock;
use bw_testkit::server::{FakeProxy, FaultServer, ProxyAnswer, ProxyProtocol};
use url::{Host, Url};

use super::{BODY, PATH, failure, serving};

/// A name no system resolves: only [`Lookups`] knows it.
pub const TARGET: &str = "files.example";

/// Knows [`TARGET`] as `127.0.0.1` and no other name, and records every
/// name it is asked for.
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
        if host == TARGET {
            return Ok(vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]);
        }
        Err(io::ErrorKind::NotFound.into())
    }
}

/// [`BODY`] on a server reached as [`TARGET`], a proxy that tunnels to it,
/// and an adapter that looks names up through [`Lookups`].
pub struct Through {
    pub server: FaultServer,
    pub proxy: FakeProxy,
    pub lookups: Arc<Lookups>,
    pub http: HttpProtocol,
}

impl Through {
    pub async fn start(protocol: ProxyProtocol, answer: ProxyAnswer) -> Self {
        Self::on(protocol, answer, Arc::new(TokioClock)).await
    }

    pub async fn on(protocol: ProxyProtocol, answer: ProxyAnswer, clock: Arc<dyn ClockPort>) -> Self {
        let server = serving(FaultServer::start().await).await;
        let upstream = format!("127.0.0.1:{}", port_of(&server))
            .parse()
            .expect("address");
        let proxy = FakeProxy::start(protocol, upstream, answer).await;
        let lookups = Arc::new(Lookups::default());
        let roots = proxy.root_certificate().into_iter().collect();
        let http = HttpProtocol::over(lookups.clone(), roots, clock).expect("client builds");
        Self {
            server,
            proxy,
            lookups,
            http,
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
        let url = format!("http://{TARGET}:{}{PATH}", port_of(&self.server));
        Url::parse(&url).expect("URL")
    }

    pub fn request(&self, url: Url, proxy: ProxySettings, read_timeout: Option<Duration>) -> RangeRequest {
        RangeRequest {
            source: SourceRef {
                id: SourceId::from_parts(1, 1),
                resource: ResourceId::from_parts(1, 2),
                locator: Locator::Url(url),
                state: None,
            },
            context: RequestContext::default(),
            options: RequestOptions {
                read_timeout,
                proxy,
                ..RequestOptions::default()
            },
            range: 0..BODY.len() as u64,
            validator: None,
        }
    }

    /// The whole body of `url`, through `proxy` unless it is bypassed.
    pub async fn download(&self, url: Url, proxy: ProxySettings) -> Result<Vec<u8>, AdapterFailure> {
        let mut stream = self
            .http
            .open(self.request(url, proxy, None))
            .await
            .map_err(failure)?;
        let mut body = Vec::new();
        while let Some(chunk) = stream.next_chunk().await.map_err(failure)? {
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

fn port_of(server: &FaultServer) -> u16 {
    server.url(PATH).port().expect("the server's port")
}
