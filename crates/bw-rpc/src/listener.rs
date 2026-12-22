//! Local IPC listeners: a Unix domain socket (`0600`, peer UID checked) or
//! a Windows named pipe that refuses remote clients.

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

#[cfg(unix)]
mod platform {
    use std::fs;
    use std::io;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::PathBuf;

    use bw_core::paths::Endpoint;
    use tokio::net::UnixListener;

    use super::Connection;

    pub struct Inner {
        listener: UnixListener,
        owner: u32,
        path: PathBuf,
    }

    pub fn bind(endpoint: &Endpoint) -> io::Result<Inner> {
        let Endpoint::Socket(path) = endpoint else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "named pipes exist only on Windows",
            ));
        };
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "socket path has no folder"))?;
        fs::create_dir_all(parent)?;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = UnixListener::bind(path)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        let owner = fs::metadata(path)?.uid();
        Ok(Inner {
            listener,
            owner,
            path: path.clone(),
        })
    }

    /// Accepts the next client running as the same user as the engine.
    pub async fn accept(inner: &mut Inner) -> io::Result<Box<dyn Connection>> {
        loop {
            let (stream, _) = inner.listener.accept().await?;
            if stream.peer_cred()?.uid() == inner.owner {
                return Ok(Box::new(stream));
            }
        }
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::io;

    use bw_core::paths::Endpoint;
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    use super::Connection;

    pub struct Inner {
        name: String,
        next: NamedPipeServer,
    }

    fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create(name)
    }

    pub fn bind(endpoint: &Endpoint) -> io::Result<Inner> {
        let Endpoint::Pipe(name) = endpoint else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Unix sockets are not used on Windows",
            ));
        };
        Ok(Inner {
            name: name.clone(),
            next: create(name, true)?,
        })
    }

    pub async fn accept(inner: &mut Inner) -> io::Result<Box<dyn Connection>> {
        inner.next.connect().await?;
        let connected = std::mem::replace(&mut inner.next, create(&inner.name, false)?);
        Ok(Box::new(connected))
    }
}
