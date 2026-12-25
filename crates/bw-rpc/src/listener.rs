use std::future::Future;
use std::io;

use bw_core::paths::Endpoint;
use tokio::io::{AsyncRead, AsyncWrite};

pub trait Connection: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Connection for T {}

pub trait Accept: Send {
    fn accept(&mut self) -> impl Future<Output = io::Result<Box<dyn Connection>>> + Send;
}

pub struct Listener {
    inner: platform::Inner,
}

impl Listener {
    /// Replaces a stale socket file; the caller must hold the data folder's
    /// lock, so no live engine owns the endpoint.
    ///
    /// On Unix the socket's folder is private from the call that makes it
    /// ([`bw_private::ensure_dir_private`]), and the socket is bound inside it,
    /// then set to `0600` (#310).
    pub fn bind(endpoint: &Endpoint) -> io::Result<Self> {
        Ok(Self {
            inner: platform::bind(endpoint)?,
        })
    }
}

impl Accept for Listener {
    async fn accept(&mut self) -> io::Result<Box<dyn Connection>> {
        platform::accept(&mut self.inner).await
    }
}

#[cfg(any(windows, test))]
mod same_user;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;
