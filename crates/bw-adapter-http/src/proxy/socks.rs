//! A SOCKS5 `CONNECT` (RFC 1928), without a sign-in. Every read has a
//! length the protocol fixes.

use std::net::IpAddr;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::failure::ProxyFailure;
use super::link::TunnelIo;

const VERSION: u8 = 5;
const NO_SIGN_IN: u8 = 0;
const NO_METHOD: u8 = 0xFF;
const CONNECT: u8 = 1;
const IPV4: u8 = 1;
const NAME: u8 = 3;
const IPV6: u8 = 4;
/// The reply "connection not allowed by ruleset": the proxy's policy,
/// which a retry does not change.
const NOT_ALLOWED: u8 = 2;

/// The reply codes after success, as RFC 1928 §6 words them.
const REPLIES: [&str; 8] = [
    "general SOCKS server failure",
    "connection not allowed by ruleset",
    "network unreachable",
    "host unreachable",
    "connection refused",
    "TTL expired",
    "command not supported",
    "address type not supported",
];

/// What the proxy connects to: a name it looks up itself, or an address.
pub(super) enum Destination {
    Name(String),
    Address(IpAddr),
}

/// The tunnel to `destination` at `port`.
pub(super) async fn handshake(
    mut stream: Box<dyn TunnelIo>,
    destination: &Destination,
    port: u16,
) -> Result<Box<dyn TunnelIo>, ProxyFailure> {
    stream.write_all(&[VERSION, 1, NO_SIGN_IN]).await.map_err(lost)?;
    let mut method = [0; 2];
    stream.read_exact(&mut method).await.map_err(lost)?;
    match method {
        [VERSION, NO_SIGN_IN] => {}
        [VERSION, NO_METHOD] => return Err(ProxyFailure::SignInNeeded),
        _ => return Err(ProxyFailure::Garbled("did not answer in SOCKS5")),
    }
    stream
        .write_all(&request(destination, port)?)
        .await
        .map_err(lost)?;
    let mut reply = [0; 4];
    stream.read_exact(&mut reply).await.map_err(lost)?;
    let [VERSION, code, 0, kind] = reply else {
        return Err(ProxyFailure::Garbled("did not answer in SOCKS5"));
    };
    if code != 0 {
        let reason = REPLIES
            .get(usize::from(code) - 1)
            .copied()
            .unwrap_or("an unknown reply");
        return Err(match code {
            NOT_ALLOWED => ProxyFailure::Forbidden(reason.to_owned()),
            _ => ProxyFailure::Refused(reason.to_owned()),
        });
    }
    skip_bound_address(&mut stream, kind).await?;
    Ok(stream)
}

fn lost(error: std::io::Error) -> ProxyFailure {
    ProxyFailure::Unreachable(error.into())
}

fn request(destination: &Destination, port: u16) -> Result<Vec<u8>, ProxyFailure> {
    let mut request = vec![VERSION, CONNECT, 0];
    match destination {
        Destination::Name(name) => {
            let length = u8::try_from(name.len())
                .map_err(|_| ProxyFailure::Refused("the name is longer than 255 bytes".to_owned()))?;
            request.extend([NAME, length]);
            request.extend_from_slice(name.as_bytes());
        }
        Destination::Address(IpAddr::V4(address)) => {
            request.push(IPV4);
            request.extend(address.octets());
        }
        Destination::Address(IpAddr::V6(address)) => {
            request.push(IPV6);
            request.extend(address.octets());
        }
    }
    request.extend(port.to_be_bytes());
    Ok(request)
}

/// Reads past the address and port the proxy bound, which a tunnel does
/// not use.
async fn skip_bound_address(stream: &mut Box<dyn TunnelIo>, kind: u8) -> Result<(), ProxyFailure> {
    let length = match kind {
        IPV4 => 4,
        IPV6 => 16,
        NAME => usize::from(stream.read_u8().await.map_err(lost)?),
        _ => return Err(ProxyFailure::Garbled("did not answer in SOCKS5")),
    };
    let mut bound = vec![0; length + 2];
    stream.read_exact(&mut bound).await.map_err(lost)?;
    Ok(())
}
