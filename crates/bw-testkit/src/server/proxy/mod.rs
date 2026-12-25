//! A proxy on `127.0.0.1` that tunnels every connection to one upstream
//! address, whatever target it is asked for, and records what it was
//! asked: HTTP `CONNECT` or a request in absolute form, over TCP or over
//! TLS, or SOCKS5 without a sign-in. Each target is recorded before its
//! tunnel opens, and each TLS handshake as it ends.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use rustls::pki_types::CertificateDer;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

use super::tls::{self, Handshake};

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
    /// `CONNECT` answers `200` with a header of this many bytes in all,
    /// its blank line included, then tunnels.
    LongHeader(usize),
    /// SOCKS5 tunnels, its reply naming the address it bound as a name.
    BoundName,
}

/// A target the proxy was asked for, as the client named it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// `CONNECT`'s `host:port`.
    Connect(String),
    /// The URL of a request sent in absolute form, which the proxy passes
    /// on; only a connection's first request is recorded.
    Absolute(String),
    /// A SOCKS5 name, which the proxy looks up.
    SocksName(String, u16),
    SocksAddress(SocketAddr),
}

/// A `200` answer whose one header is padded to make it longer.
const PADDED_HEADER: &str = "HTTP/1.1 200 OK\r\nX-Pad: \r\n\r\n";

/// Stops accepting when dropped.
#[derive(Debug)]
pub struct FakeProxy {
    address: SocketAddr,
    root: Option<CertificateDer<'static>>,
    asked: Arc<watch::Sender<Vec<Asked>>>,
    handshakes: Handshakes,
    accept: JoinHandle<()>,
}

type Handshakes = Arc<Mutex<Vec<Handshake>>>;

#[derive(Clone)]
struct Setup {
    upstream: SocketAddr,
    answer: ProxyAnswer,
    asked: Arc<watch::Sender<Vec<Asked>>>,
    handshakes: Handshakes,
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
        let handshakes = Handshakes::default();
        let setup = Setup {
            upstream,
            answer,
            asked: Arc::clone(&asked),
            handshakes: Arc::clone(&handshakes),
        };
        let accept = tokio::spawn(accept_loop(listener, protocol, acceptor, setup));
        Self {
            address,
            root,
            asked,
            handshakes,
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

    /// The TLS handshake of each connection to an `https` proxy, in order.
    pub fn handshakes(&self) -> Vec<Handshake> {
        self.handshakes.lock().expect("handshakes lock").clone()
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
                    let handshake = Handshake::of(stream.get_ref().1);
                    setup.handshakes.lock().expect("handshakes lock").push(handshake);
                    connect(stream, setup).await;
                }
                (_, None) => connect(stream, setup).await,
            }
        });
    }
}

/// `CONNECT`, or the first request of a connection in absolute form,
/// which is passed on to the upstream as it came.
async fn connect<S: AsyncRead + AsyncWrite + Unpin>(stream: S, setup: Setup) {
    let mut reader = BufReader::new(stream);
    let Some(head) = read_head(&mut reader).await else {
        return;
    };
    let mut words = head.split_whitespace();
    let is_connect = words.next() == Some("CONNECT");
    let target = words.next().unwrap_or_default().to_owned();
    let asked = if is_connect {
        Asked::Connect(target)
    } else {
        Asked::Absolute(target)
    };
    setup.asked.send_modify(|all| all.push(asked));
    let answer = match setup.answer {
        ProxyAnswer::Tunnel if !is_connect => return forward(reader, &head, setup.upstream).await,
        ProxyAnswer::Tunnel => "HTTP/1.1 200 Connection established\r\n\r\n".to_owned(),
        ProxyAnswer::LongHeader(length) => {
            let pad = length.saturating_sub(PADDED_HEADER.len());
            PADDED_HEADER.replacen("X-Pad: ", &format!("X-Pad: {}", "a".repeat(pad)), 1)
        }
        ProxyAnswer::Status(status) => {
            let answer = format!("HTTP/1.1 {status} Refused\r\nContent-Length: 0\r\n\r\n");
            let _ = reader.write_all(answer.as_bytes()).await;
            return;
        }
        _ => std::future::pending().await,
    };
    if reader.write_all(answer.as_bytes()).await.is_ok() {
        tunnel(reader, setup.upstream).await;
    }
}

/// The request line and headers, through the blank line that ends them.
async fn read_head<S: AsyncRead + Unpin>(reader: &mut BufReader<S>) -> Option<String> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        let read = reader.read_line(&mut head).await.ok()?;
        if read == 0 {
            return None;
        }
    }
    Some(head)
}

async fn forward<S: AsyncRead + AsyncWrite + Unpin>(mut client: S, head: &str, upstream: SocketAddr) {
    let Ok(mut server) = TcpStream::connect(upstream).await else {
        return;
    };
    if server.write_all(head.as_bytes()).await.is_ok() {
        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
    }
}

async fn tunnel<S: AsyncRead + AsyncWrite + Unpin>(mut client: S, upstream: SocketAddr) {
    let Ok(mut server) = TcpStream::connect(upstream).await else {
        return;
    };
    let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
}
