//! A connection for a request's target: a TCP stream of its own, a tunnel
//! through a proxy, or a connection to an HTTP proxy that takes the
//! request in absolute form.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use hyper_util::client::legacy::connect::{Connected, Connection};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;

/// What a tunnel runs over: TCP, or TLS to the proxy.
pub(crate) trait TunnelIo: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> TunnelIo for T {}

pub(crate) enum Link {
    Direct(TcpStream),
    Tunnel(Box<dyn TunnelIo>),
    /// To an HTTP proxy, which is sent each request in absolute form.
    Proxied(Box<dyn TunnelIo>),
}

impl Link {
    fn io(self: Pin<&mut Self>) -> Pin<&mut dyn TunnelIo> {
        match self.get_mut() {
            Self::Direct(stream) => Pin::new(stream),
            Self::Tunnel(stream) | Self::Proxied(stream) => Pin::new(&mut **stream),
        }
    }
}

impl AsyncRead for Link {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.io().poll_read(context, buffer)
    }
}

impl AsyncWrite for Link {
    fn poll_write(self: Pin<&mut Self>, context: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        self.io().poll_write(context, bytes)
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.io().poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.io().poll_shutdown(context)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffers: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        self.io().poll_write_vectored(context, buffers)
    }

    fn is_write_vectored(&self) -> bool {
        match self {
            Self::Direct(stream) => stream.is_write_vectored(),
            Self::Tunnel(stream) | Self::Proxied(stream) => stream.is_write_vectored(),
        }
    }
}

/// A tunnel tells hyper nothing about the proxy: requests in it go to
/// the target as if connected straight to it. Over a proxied connection
/// hyper writes each request in absolute form.
impl Connection for Link {
    fn connected(&self) -> Connected {
        match self {
            Self::Direct(stream) => stream.connected(),
            Self::Tunnel(_) => Connected::new(),
            Self::Proxied(_) => Connected::new().proxy(true),
        }
    }
}
