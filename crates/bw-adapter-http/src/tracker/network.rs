//! Injected so that tests can stand a tracker behind a public address; the
//! client checks every address a network gives it.

use std::io;
use std::net::{SocketAddr, ToSocketAddrs};

use async_trait::async_trait;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::OwnedSemaphorePermit;

/// Held until its lookup has ended, so a lookup that outlives its announce
/// still holds its place.
#[derive(Debug)]
pub struct LookupPermit {
    _slot: OwnedSemaphorePermit,
}

impl LookupPermit {
    pub(super) fn new(slot: OwnedSemaphorePermit) -> Self {
        Self { _slot: slot }
    }
}

#[async_trait]
pub trait TrackerNetwork: Send + Sync + 'static {
    async fn lookup(&self, host: &str, port: u16, permit: LookupPermit) -> io::Result<Vec<SocketAddr>>;

    async fn connect(&self, address: SocketAddr) -> io::Result<TcpStream>;

    async fn bind(&self, tracker: SocketAddr) -> io::Result<Box<dyn TrackerSocket>>;
}

#[async_trait]
pub trait TrackerSocket: Send + Sync {
    async fn send(&self, datagram: &[u8]) -> io::Result<()>;

    /// One longer than `buffer` fills it and counts as `buffer`'s length.
    async fn recv(&self, buffer: &mut [u8]) -> io::Result<(usize, SocketAddr)>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemNetwork;

#[async_trait]
impl TrackerNetwork for SystemNetwork {
    async fn lookup(&self, host: &str, port: u16, permit: LookupPermit) -> io::Result<Vec<SocketAddr>> {
        let host = host.to_owned();
        let lookup = move || {
            let _held = permit;
            (host.as_str(), port).to_socket_addrs().map(Iterator::collect)
        };
        tokio::task::spawn_blocking(lookup)
            .await
            .map_err(io::Error::other)?
    }

    async fn connect(&self, address: SocketAddr) -> io::Result<TcpStream> {
        TcpStream::connect(address).await
    }

    async fn bind(&self, tracker: SocketAddr) -> io::Result<Box<dyn TrackerSocket>> {
        let local: SocketAddr = if tracker.is_ipv6() {
            (std::net::Ipv6Addr::UNSPECIFIED, 0).into()
        } else {
            (std::net::Ipv4Addr::UNSPECIFIED, 0).into()
        };
        let socket = UdpSocket::bind(local).await?;
        // Only the tracker's datagrams arrive on a connected socket.
        socket.connect(tracker).await?;
        Ok(Box::new(SystemSocket { socket, tracker }))
    }
}

struct SystemSocket {
    socket: UdpSocket,
    tracker: SocketAddr,
}

#[async_trait]
impl TrackerSocket for SystemSocket {
    async fn send(&self, datagram: &[u8]) -> io::Result<()> {
        self.socket.send(datagram).await.map(drop)
    }

    async fn recv(&self, buffer: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        match self.socket.recv(buffer).await {
            Ok(length) => Ok((length, self.tracker)),
            Err(error) if is_too_long(&error) => Ok((buffer.len(), self.tracker)),
            Err(error) => Err(error),
        }
    }
}

/// Windows fails a read into a buffer shorter than the datagram
/// (`WSAEMSGSIZE`) where Unix cuts it; both count as a full buffer.
fn is_too_long(error: &io::Error) -> bool {
    const WSAEMSGSIZE: i32 = 10040;
    cfg!(windows) && error.raw_os_error() == Some(WSAEMSGSIZE)
}
