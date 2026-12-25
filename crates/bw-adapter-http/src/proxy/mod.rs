//! Where each connection goes (FEATURES F-2.5): straight to its target,
//! or through the manual proxy, decided on the target's name or address
//! before any lookup, or, in manual mode without a host or port, nowhere:
//! a target the proxy would carry fails without connecting, and loopback
//! and bypassed ones still go direct; `localhost` and the names under it, a
//! target's or the proxy's own, are this machine and never looked up. Through an
//! HTTP or HTTPS proxy, a plain-http target's requests go in absolute
//! form and an `https` target gets a `CONNECT` tunnel; SOCKS5 tunnels
//! both. A direct target's unspecified addresses are dropped from its
//! lookup; the proxy's own address is the person's choice and is not
//! checked. Reaching the proxy and a tunnel's handshake are bounded by
//! the read timeout on the engine's clock.

mod connect;
mod failure;
mod link;
#[cfg(test)]
mod resetting;
mod socks;

use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bw_core::ports::ClockPort;
use bw_core::proxy::{ManualProxy, ProxyKind, ProxySettings, Route};
use http::Uri;
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioIo;
use tower_service::Service;
use url::Host;

pub(crate) use failure::{ProxyFailure, as_failure};
pub(crate) use link::Link;
use link::TunnelIo;

use crate::resolver::{NameLookup, Resolver, Unresolved, connectable};

type BoxError = Box<dyn std::error::Error + Send + Sync>;
type Connecting = Pin<Box<dyn Future<Output = Result<TokioIo<Link>, BoxError>> + Send>>;

/// Makes every connection of one pool, under one set of proxy settings.
#[derive(Clone)]
pub(crate) struct Connector {
    /// TCP to a direct target, whose unspecified addresses are dropped.
    pub tcp: HttpConnector<Resolver>,
    /// TCP to the proxy, at whatever address its host has.
    pub proxy_tcp: HttpConnector<Resolver>,
    /// TLS to an `https` proxy, whose certificate is always checked.
    pub to_proxy: HttpsConnector<HttpConnector<Resolver>>,
    pub lookup: Arc<dyn NameLookup>,
    pub proxy: Arc<ProxySettings>,
    pub clock: Arc<dyn ClockPort>,
    pub read_timeout: Option<Duration>,
}

impl Service<Uri> for Connector {
    type Response = TokioIo<Link>;
    type Error = BoxError;
    type Future = Connecting;

    fn poll_ready(&mut self, _context: &mut Context<'_>) -> Poll<Result<(), BoxError>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, uri: Uri) -> Connecting {
        let connector = self.clone();
        Box::pin(async move { connector.connect(uri).await.map(TokioIo::new) })
    }
}

/// A request's target as its URI names it.
struct Target {
    host: Host<String>,
    port: u16,
    is_https: bool,
}

impl Target {
    fn of(uri: &Uri) -> Result<Self, BoxError> {
        let is_https = uri.scheme_str() == Some("https");
        let port = uri.port_u16().unwrap_or(if is_https { 443 } else { 80 });
        let host = uri.host().ok_or("the request has no host")?;
        Ok(Self {
            host: Host::parse(host)?,
            port,
            is_https,
        })
    }
}

impl Connector {
    async fn connect(self, uri: Uri) -> Result<Link, BoxError> {
        let target = Target::of(&uri)?;
        match self.proxy.route_for(&target.host) {
            Route::Direct => {
                let stream = self.tcp.clone().call(uri).await?;
                Ok(Link::Direct(stream.into_inner()))
            }
            Route::Through(proxy) => self.within(self.through(&proxy, &target)).await,
            Route::Unusable => Err(ProxyFailure::Unset.into()),
        }
    }

    /// `work`, or a silent proxy once the read timeout passes.
    async fn within(&self, work: impl Future<Output = Result<Link, BoxError>>) -> Result<Link, BoxError> {
        let Some(timeout) = self.read_timeout else {
            return work.await;
        };
        tokio::select! {
            biased;
            link = work => link,
            () = self.clock.sleep(timeout) => Err(ProxyFailure::Silent(timeout).into()),
        }
    }

    async fn through(&self, proxy: &ManualProxy, target: &Target) -> Result<Link, BoxError> {
        let stream = self.reach(proxy).await?;
        let tunnel = match proxy.kind {
            ProxyKind::Http | ProxyKind::Https if !target.is_https => return Ok(Link::Proxied(stream)),
            ProxyKind::Http | ProxyKind::Https => {
                let authority = format!("{}:{}", target.host, target.port);
                connect::handshake(stream, &authority).await?
            }
            ProxyKind::Socks5 => {
                let destination = self.destination(proxy, &target.host).await?;
                socks::handshake(stream, &destination, target.port).await?
            }
        };
        Ok(Link::Tunnel(tunnel))
    }

    /// TCP to the proxy, and TLS over it for an `https` proxy.
    async fn reach(&self, proxy: &ManualProxy) -> Result<Box<dyn TunnelIo>, ProxyFailure> {
        let scheme = if proxy.kind == ProxyKind::Https {
            "https"
        } else {
            "http"
        };
        let uri: Uri = format!("{scheme}://{}:{}", proxy.host, proxy.port)
            .parse()
            .map_err(|error: http::uri::InvalidUri| ProxyFailure::Unreachable(error.into()))?;
        if proxy.kind == ProxyKind::Https {
            let stream = self
                .to_proxy
                .clone()
                .call(uri)
                .await
                .map_err(ProxyFailure::reaching)?;
            return Ok(Box::new(TokioIo::new(stream)));
        }
        let stream = self
            .proxy_tcp
            .clone()
            .call(uri)
            .await
            .map_err(ProxyFailure::reaching)?;
        Ok(Box::new(stream.into_inner()))
    }

    /// What a SOCKS5 proxy is asked to connect to: the name itself with
    /// remote DNS, which is then never looked up here; without it, the
    /// first address of the name's lookup that names a host.
    async fn destination(
        &self,
        proxy: &ManualProxy,
        host: &Host<String>,
    ) -> Result<socks::Destination, BoxError> {
        let name = match host {
            Host::Domain(name) => name,
            Host::Ipv4(address) => return Ok(socks::Destination::Address(IpAddr::V4(*address))),
            Host::Ipv6(address) => return Ok(socks::Destination::Address(IpAddr::V6(*address))),
        };
        if proxy.remote_dns {
            return Ok(socks::Destination::Name(name.clone()));
        }
        let addresses = self.lookup.lookup(name).await.map_err(Unresolved)?;
        let first = connectable(name, addresses)?.first().copied();
        let address = first.ok_or_else(|| Unresolved(std::io::ErrorKind::NotFound.into()))?;
        Ok(socks::Destination::Address(address))
    }
}
