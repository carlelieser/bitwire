//! Local IPC listeners: a Unix domain socket (`0600`, peer UID checked) or
//! a Windows named pipe (owner-only, client SID checked) that refuses
//! remote clients.

use std::future::Future;
use std::io;

use bw_core::paths::Endpoint;
use tokio::io::{AsyncRead, AsyncWrite};

/// A connected local client.
pub trait Connection: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Connection for T {}

/// Where a server's connections come from.
pub trait Accept: Send {
    /// The next connected client.
    fn accept(&mut self) -> impl Future<Output = io::Result<Box<dyn Connection>>> + Send;
}

pub struct Listener {
    inner: platform::Inner,
}

impl Listener {
    /// Binds `endpoint`, replacing a stale socket file. The caller must hold
    /// the data folder's lock, so no live engine owns the endpoint.
    ///
    /// On Unix the socket's folder is private from the call that makes it
    /// ([`bw_private::ensure_dir_private`]): made `0700`, and any folder
    /// missing above it closed to others' writes, whatever the umask. One
    /// already there is narrowed to `0700` when it is the user's and others
    /// could only read it, and refused when it is another user's or others
    /// could write in it. The socket is bound inside that folder, which
    /// nobody else can reach, then set to `0600` (#310).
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
