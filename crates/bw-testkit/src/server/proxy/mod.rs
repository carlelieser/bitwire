//! A proxy on `127.0.0.1` that tunnels every connection to one upstream
//! address, whatever target it is asked for, and records what it was
//! asked: HTTP `CONNECT` over TCP or over TLS, or SOCKS5 without a
//! sign-in. Each target is recorded before its tunnel opens.

use std::net::SocketAddr;
use std::sync::Arc;

use rustls::pki_types::CertificateDer;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

use super::tls;

mod socks;

/// How the proxy is spoken to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyProtocol {
    Http,
    /// HTTP `CONNECT` over TLS, with a certificate for `127.0.0.1`.
    Https,
    Socks5,
}

/// What the proxy does with each connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyAnswer {
    Tunnel,
    /// `CONNECT` answers this status, such as `407`, and closes.
    Status(u16),
    /// SOCKS5 accepts none of the client's sign-in methods.
    NoMethod,
    /// SOCKS5 answers this reply code, such as `5` (refused), and closes.
    Reply(u8),
    /// Reads the request and never answers.
    Silent,
    /// `CONNECT` answers `200` with a header of this many bytes, then
    /// tunnels.
    LongHeader(usize),
}

/// A target the proxy was asked for, as the client named it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// `CONNECT`'s `host:port`.
    Connect(String),
    /// A SOCKS5 name, which the proxy looks up.
    SocksName(String, u16),
    SocksAddress(SocketAddr),
}

/// Stops accepting when dropped.
#[derive(Debug)]
pub struct FakeProxy {
    address: SocketAddr,
    root: Option<CertificateDer<'static>>,
    asked: Arc<watch::Sender<Vec<Asked>>>,
    accept: JoinHandle<()>,
}

#[derive(Clone)]
struct Setup {
    upstream: SocketAddr,
    answer: ProxyAnswer,
    asked: Arc<watch::Sender<Vec<Asked>>>,
}

impl FakeProxy {
    /// Tunnels to `upstream`; must be called inside a Tokio runtime.
    pub async fn start(protocol: ProxyProtocol, upstream: SocketAddr, answer: ProxyAnswer) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind fake proxy");
        let address = listener.local_addr().expect("fake proxy address");
        let tls = (protocol == ProxyProtocol::Https).then(tls::generate);
        let root = tls.as_ref().map(|tls| tls.root.clone());
        let acceptor = tls.map(|tls| tls.acceptor);
        let asked = Arc::new(watch::Sender::new(Vec::new()));
        let setup = Setup {
            upstream,
            answer,
            asked: Arc::clone(&asked),
        };
        let accept = tokio::spawn(accept_loop(listener, protocol, acceptor, setup));
        Self {
            address,
            root,
            asked,
            accept,
        }
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The CA an `https` proxy's certificate chains to.
    pub fn root_certificate(&self) -> Option<CertificateDer<'static>> {
        self.root.clone()
    }

    /// Every target asked for so far, in order.
    pub fn asked(&self) -> Vec<Asked> {
        self.asked.borrow().clone()
    }

    /// Waits until `count` targets were asked for.
    pub async fn asked_at_least(&self, count: usize) {
        let mut asked = self.asked.subscribe();
        let seen = asked.wait_for(|asked| asked.len() >= count).await;
        seen.expect("the proxy lives");
    }
}

impl Drop for FakeProxy {
    fn drop(&mut self) {
        self.accept.abort();
    }
}

async fn accept_loop(
    listener: TcpListener,
    protocol: ProxyProtocol,
    acceptor: Option<TlsAcceptor>,
    setup: Setup,
) {
    while let Ok((stream, _)) = listener.accept().await {
        let (acceptor, setup) = (acceptor.clone(), setup.clone());
        tokio::spawn(async move {
            match (protocol, acceptor) {
                (ProxyProtocol::Socks5, _) => socks::serve(stream, setup).await,
                (_, Some(acceptor)) => {
                    let Ok(stream) = acceptor.accept(stream).await else {
                        return;
                    };
                    connect(stream, setup).await;
                }
                (_, None) => connect(stream, setup).await,
            }
        });
    }
}

async fn connect<S: AsyncRead + AsyncWrite + Unpin>(stream: S, setup: Setup) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let Ok(_) = reader.read_line(&mut line).await else {
        return;
    };
    let authority = line.split_whitespace().nth(1).unwrap_or_default().to_owned();
    loop {
        let mut header = String::new();
        let read = reader.read_line(&mut header).await.unwrap_or(0);
        if read == 0 || header == "\r\n" {
            break;
        }
    }
    setup
        .asked
        .send_modify(|asked| asked.push(Asked::Connect(authority)));
    match setup.answer {
        ProxyAnswer::Tunnel => {
            let answered = reader
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .await;
            if answered.is_ok() {
                tunnel(reader, setup.upstream).await;
            }
        }
        ProxyAnswer::LongHeader(length) => {
            let answer = format!("HTTP/1.1 200 OK\r\nX-Pad: {}\r\n\r\n", "a".repeat(length));
            if reader.write_all(answer.as_bytes()).await.is_ok() {
                tunnel(reader, setup.upstream).await;
            }
        }
        ProxyAnswer::Status(status) => {
            let answer = format!("HTTP/1.1 {status} Refused\r\nContent-Length: 0\r\n\r\n");
            let _ = reader.write_all(answer.as_bytes()).await;
        }
        _ => std::future::pending().await,
    }
}

async fn tunnel<S: AsyncRead + AsyncWrite + Unpin>(mut client: S, upstream: SocketAddr) {
    let Ok(mut server) = TcpStream::connect(upstream).await else {
        return;
    };
    let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
}
