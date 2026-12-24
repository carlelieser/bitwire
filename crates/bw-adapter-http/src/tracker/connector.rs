//! How HTTP(S) announces connect: through the guard's lookup and the
//! injected network, to public addresses only.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use http::Uri;
use hyper_util::rt::TokioIo;
use tokio::net::TcpStream;
use tower_service::Service;

use super::guard::{Guard, Unreached};

#[derive(Clone)]
pub(super) struct Connector(pub(super) Guard);

type Connecting = Pin<Box<dyn Future<Output = Result<TokioIo<TcpStream>, Unreached>> + Send>>;

impl Service<Uri> for Connector {
    type Response = TokioIo<TcpStream>;
    type Error = Unreached;
    type Future = Connecting;

    fn poll_ready(&mut self, _context: &mut Context<'_>) -> Poll<Result<(), Unreached>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, uri: Uri) -> Connecting {
        let guard = self.0.clone();
        Box::pin(async move { connect(&guard, &uri).await })
    }
}

/// The first public address of `uri`'s host that takes a connection.
async fn connect(guard: &Guard, uri: &Uri) -> Result<TokioIo<TcpStream>, Unreached> {
    let is_https = uri.scheme_str() == Some("https");
    let port = uri.port_u16().unwrap_or(if is_https { 443 } else { 80 });
    let host = uri.host().ok_or(Unreached::Connect)?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    for address in guard.addresses(host, port).await? {
        if let Ok(stream) = guard.network().connect(address).await {
            return Ok(TokioIo::new(stream));
        }
    }
    Err(Unreached::Connect)
}
