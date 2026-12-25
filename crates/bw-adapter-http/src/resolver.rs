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
/// loopback name is never looked up. For a target, an unspecified address
/// in an answer is dropped: it names no host, and connecting to it reaches
/// this machine (A-141). An answer with no other address is a name that
/// did not resolve. The proxy's own answer is the person's and kept whole.
#[derive(Clone)]
pub(crate) struct Resolver {
    lookup: Arc<dyn NameLookup>,
    is_for_targets: bool,
}

impl Resolver {
    /// For the targets of direct connections.
    pub(crate) fn for_targets(lookup: Arc<dyn NameLookup>) -> Self {
        Self {
            lookup,
            is_for_targets: true,
        }
    }

    /// For the manual proxy's own host.
    pub(crate) fn for_proxy(lookup: Arc<dyn NameLookup>) -> Self {
        Self {
            lookup,
            is_for_targets: false,
        }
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
        let lookup = Arc::clone(&self.lookup);
        let is_for_targets = self.is_for_targets;
        Box::pin(async move {
            let mut addresses = lookup.lookup(name.as_str()).await.map_err(Unresolved)?;
            if is_for_targets {
                addresses = connectable(name.as_str(), addresses)?.into_vec();
            }
            let sockets = addresses.into_iter().map(|address| SocketAddr::new(address, 0));
            Ok(sockets.collect::<Vec<_>>().into_iter())
        })
    }
}

/// The addresses a lookup answered that name a host, in its order: at
/// least one, by its type.
pub(crate) struct Connectable {
    first: IpAddr,
    rest: Vec<IpAddr>,
}

impl Connectable {
    pub fn first(&self) -> IpAddr {
        self.first
    }

    pub fn into_vec(self) -> Vec<IpAddr> {
        std::iter::once(self.first).chain(self.rest).collect()
    }
}

/// The addresses a lookup of `name` answered that name a host: an
/// unspecified one is dropped, and none left is a name that did not
/// resolve (A-141).
pub(crate) fn connectable(name: &str, addresses: Vec<IpAddr>) -> Result<Connectable, Unresolved> {
    let mut kept = addresses
        .into_iter()
        .filter(|address| !address.to_canonical().is_unspecified());
    let Some(first) = kept.next() else {
        let reason = format!("{name} resolved only to an unspecified address");
        return Err(Unresolved(io::Error::new(io::ErrorKind::NotFound, reason)));
    };
    Ok(Connectable {
        first,
        rest: kept.collect(),
    })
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

#[cfg(test)]
mod tests {
    use std::io;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
    use std::str::FromStr;
    use std::sync::Arc;

    use async_trait::async_trait;
    use hyper_util::client::legacy::connect::dns::Name;
    use tower_service::Service;

    use super::{NameLookup, Resolver};

    /// Answers every name with the same addresses.
    struct Answering(Vec<IpAddr>);

    #[async_trait]
    impl NameLookup for Answering {
        async fn lookup(&self, _host: &str) -> io::Result<Vec<IpAddr>> {
            Ok(self.0.clone())
        }
    }

    async fn resolved(addresses: Vec<IpAddr>) -> Result<Vec<SocketAddr>, super::Unresolved> {
        let mut resolver = Resolver::for_targets(Arc::new(Answering(addresses)));
        let name = Name::from_str("files.example").expect("a name");
        resolver.call(name).await.map(Iterator::collect)
    }

    #[tokio::test]
    async fn an_unspecified_address_in_an_answer_is_dropped() {
        let public = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));

        let sockets = resolved(vec![IpAddr::V4(Ipv4Addr::UNSPECIFIED), public]).await;

        assert_eq!(
            sockets.expect("one address is left"),
            [SocketAddr::new(public, 0)]
        );
    }

    #[tokio::test]
    async fn a_name_that_only_ends_in_localhost_is_looked_up() {
        let public = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));

        for name in ["notlocalhost", "foo.notlocalhost"] {
            let mut resolver = Resolver::for_targets(Arc::new(Answering(vec![public])));
            let name = Name::from_str(name).expect("a name");
            let sockets: Vec<SocketAddr> = resolver.call(name).await.expect("resolves").collect();

            assert_eq!(sockets, [SocketAddr::new(public, 0)]);
        }
    }

    #[tokio::test]
    async fn the_proxy_s_own_answer_is_kept_whole() {
        let unspecified = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
        let mut resolver = Resolver::for_proxy(Arc::new(Answering(vec![unspecified])));

        let name = Name::from_str("proxy.example").expect("a name");
        let sockets: Vec<SocketAddr> = resolver.call(name).await.expect("resolves").collect();

        assert_eq!(sockets, [SocketAddr::new(unspecified, 0)]);
    }

    #[tokio::test]
    async fn an_answer_of_unspecified_addresses_alone_does_not_resolve() {
        let mapped = Ipv4Addr::UNSPECIFIED.to_ipv6_mapped();

        let unresolved = resolved(vec![IpAddr::V6(Ipv6Addr::UNSPECIFIED), IpAddr::V6(mapped)]).await;

        let error = unresolved.expect_err("no address is left");
        assert_eq!(
            error.to_string(),
            "files.example resolved only to an unspecified address"
        );
    }
}
