//! Name lookup whose failures say so, so a request that never reached the
//! server can report that its host did not resolve.

use std::fmt;
use std::future::Future;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::str::FromStr;
use std::sync::Arc;
use std::task::{Context, Poll};

use async_trait::async_trait;
use bw_core::proxy::is_loopback_name;
use hyper_util::client::legacy::connect::dns::{GaiResolver, Name};
use tower_service::Service;
use url::Host;

/// The name lookups of the HTTP adapter's connections. Injected so that a
/// test can see which names were looked up.
#[async_trait]
pub trait NameLookup: Send + Sync + 'static {
    /// The addresses of `host`.
    async fn lookup(&self, host: &str) -> io::Result<Vec<IpAddr>>;
}

/// The system's: `getaddrinfo` on Tokio's blocking pool.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemLookup;

#[async_trait]
impl NameLookup for SystemLookup {
    async fn lookup(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        let name =
            Name::from_str(host).map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let addresses = GaiResolver::new().call(name).await?;
        Ok(addresses.map(|address| address.ip()).collect())
    }
}

/// Looks names up through a [`NameLookup`], for hyper's connector; a
/// loopback name is never looked up.
#[derive(Clone)]
pub(crate) struct Resolver(Arc<dyn NameLookup>);

impl Resolver {
    pub(crate) fn new(lookup: Arc<dyn NameLookup>) -> Self {
        Self(lookup)
    }
}

/// A host name the system could not resolve.
#[derive(Debug)]
pub(crate) struct Unresolved(pub(crate) io::Error);

impl fmt::Display for Unresolved {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl std::error::Error for Unresolved {}

type Addresses = std::vec::IntoIter<SocketAddr>;
type Lookup = Pin<Box<dyn Future<Output = Result<Addresses, Unresolved>> + Send>>;

impl Service<Name> for Resolver {
    type Response = Addresses;
    type Error = Unresolved;
    type Future = Lookup;

    fn poll_ready(&mut self, _context: &mut Context<'_>) -> Poll<Result<(), Unresolved>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, name: Name) -> Lookup {
        if is_loopback_name(&Host::Domain(name.as_str())) {
            return Box::pin(std::future::ready(Ok(loopback())));
        }
        let lookup = Arc::clone(&self.0);
        Box::pin(async move {
            let addresses = lookup.lookup(name.as_str()).await.map_err(Unresolved)?;
            let sockets = addresses.into_iter().map(|address| SocketAddr::new(address, 0));
            Ok(sockets.collect::<Vec<_>>().into_iter())
        })
    }
}

/// This machine, `127.0.0.1` and then `::1`: the addresses of `localhost`
/// and of every name under it, never looked up, since a resolver that
/// answered another address would send the request there, past the proxy
/// (RFC 6761 §6.3).
fn loopback() -> Addresses {
    let addresses = [IpAddr::V4(Ipv4Addr::LOCALHOST), IpAddr::V6(Ipv6Addr::LOCALHOST)];
    let sockets: Vec<SocketAddr> = addresses
        .into_iter()
        .map(|address| SocketAddr::new(address, 0))
        .collect();
    sockets.into_iter()
}
