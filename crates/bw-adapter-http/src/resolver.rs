//! Name lookup whose failures say so, so a request that never reached the
//! server can report that its host did not resolve. A lookup for a
//! tracker keeps only the addresses its reach allows, checked on every
//! lookup, so a name that later resolves to this computer or its network
//! (DNS rebinding) is still refused.

use std::fmt;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};

use hyper_util::client::legacy::connect::dns::{GaiResolver, Name};
use tower_service::Service;

use crate::tracker::Reach;

/// The system resolver, through `getaddrinfo`.
#[derive(Clone, Debug)]
pub(crate) struct Resolver {
    gai: GaiResolver,
    reach: Option<Reach>,
}

impl Resolver {
    pub(crate) fn new() -> Self {
        Self {
            gai: GaiResolver::new(),
            reach: None,
        }
    }

    /// Keeps only the addresses `reach` allows.
    pub(crate) fn reaching(reach: Reach) -> Self {
        Self {
            gai: GaiResolver::new(),
            reach: Some(reach),
        }
    }
}

/// A host name the system could not resolve, or that resolved only to
/// addresses the lookup may not use.
#[derive(Debug)]
pub(crate) enum Unresolved {
    Lookup(std::io::Error),
    NotAllowed,
}

impl fmt::Display for Unresolved {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lookup(error) => write!(formatter, "{error}"),
            Self::NotAllowed => formatter.write_str("every address is on this computer or its network"),
        }
    }
}

impl std::error::Error for Unresolved {}

type Addresses = std::vec::IntoIter<SocketAddr>;
type Lookup = Pin<Box<dyn Future<Output = Result<Addresses, Unresolved>> + Send>>;

impl Service<Name> for Resolver {
    type Response = Addresses;
    type Error = Unresolved;
    type Future = Lookup;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Unresolved>> {
        self.gai.poll_ready(context).map_err(Unresolved::Lookup)
    }

    fn call(&mut self, name: Name) -> Lookup {
        let (lookup, reach) = (self.gai.call(name), self.reach);
        Box::pin(async move {
            let found: Vec<SocketAddr> = lookup.await.map_err(Unresolved::Lookup)?.collect();
            match reach {
                None => Ok(found.into_iter()),
                Some(reach) => reach.allowed(found).ok_or(Unresolved::NotAllowed),
            }
        })
    }
}
