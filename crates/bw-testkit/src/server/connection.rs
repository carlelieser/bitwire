//! Accepting connections and counting what the server has open.

use std::sync::Arc;

use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

use super::tls::Handshake;
use super::wire::track;
use super::{ConnectionId, State, respond};

pub(super) async fn accept_loop(listener: TcpListener, tls: Option<TlsAcceptor>, state: State) {
    let mut accepted = 0;
    while let Ok((stream, _)) = listener.accept().await {
        accepted += 1;
        let state = Arc::clone(&state);
        let tls = tls.clone();
        tokio::spawn(async move {
            let _open = Open::connection(&state);
            match tls {
                Some(acceptor) => {
                    if let Ok(stream) = acceptor.accept(stream).await {
                        let handshake = Handshake::of(stream.get_ref().1);
                        state
                            .lock()
                            .expect("fault server lock")
                            .handshakes
                            .push(handshake);
                        serve_connection(stream, state, ConnectionId(accepted)).await;
                    }
                }
                None => serve_connection::<TcpStream>(stream, state, ConnectionId(accepted)).await,
            }
        });
    }
}

async fn serve_connection<S>(stream: S, state: State, id: ConnectionId)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (stream, flushes) = track(stream);
    let service = service_fn(move |mut request: hyper::Request<hyper::body::Incoming>| {
        request.extensions_mut().insert(id);
        request.extensions_mut().insert(flushes.clone());
        respond::respond(Arc::clone(&state), request)
    });
    // A dropped connection is a fault this server injects on purpose.
    let _ = auto::Builder::new(TokioExecutor::new())
        .serve_connection(TokioIo::new(stream), service)
        .await;
}

/// Counts a connection or a response as open until dropped.
pub(super) struct Open {
    state: State,
    is_connection: bool,
}

impl Open {
    fn connection(state: &State) -> Self {
        Self::count(state, true)
    }

    pub(super) fn response(state: &State) -> Self {
        Self::count(state, false)
    }

    fn count(state: &State, is_connection: bool) -> Self {
        let mut shared = state.lock().expect("fault server lock");
        shared.tally(|connections| {
            if is_connection {
                connections.accepted += 1;
                connections.open += 1;
                connections.peak_open = connections.peak_open.max(connections.open);
            } else {
                connections.in_flight += 1;
                connections.peak_in_flight = connections.peak_in_flight.max(connections.in_flight);
            }
        });
        Self {
            state: Arc::clone(state),
            is_connection,
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let is_connection = self.is_connection;
        let mut shared = self.state.lock().expect("fault server lock");
        shared.tally(|connections| {
            let count = if is_connection {
                &mut connections.open
            } else {
                &mut connections.in_flight
            };
            *count = count.saturating_sub(1);
        });
    }
}
