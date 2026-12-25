//! A SOCKS5 `CONNECT` (RFC 1928), without a sign-in. Every read has a
//! length the protocol fixes. A close or a reset before the proxy's first
//! byte is an unreachable proxy; after it, an answer cut short.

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
/// The replies a retry does not change: "connection not allowed by
/// ruleset", the proxy's policy, and "command not supported" and "address
/// type not supported", what the proxy can do.
const FATAL_REPLIES: [u8; 3] = [2, 7, 8];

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
    let version = stream.read_u8().await.map_err(lost)?;
    match [version, stream.read_u8().await.map_err(cut)?] {
        [VERSION, NO_SIGN_IN] => {}
        [VERSION, NO_METHOD] => return Err(ProxyFailure::SignInNeeded),
        [VERSION, _] => {
            return Err(ProxyFailure::Forbidden(
                "it chose a method Bitwire did not offer".to_owned(),
            ));
        }
        _ => return Err(ProxyFailure::Garbled("did not answer in SOCKS5")),
    }
    stream
        .write_all(&request(destination, port)?)
        .await
        .map_err(cut)?;
    let mut reply = [0; 4];
    stream.read_exact(&mut reply).await.map_err(cut)?;
    let [VERSION, code, 0, kind] = reply else {
        return Err(ProxyFailure::Garbled("did not answer in SOCKS5"));
    };
    if code != 0 {
        return Err(refusal(code));
    }
    skip_bound_address(&mut stream, kind).await?;
    Ok(stream)
}

/// The failure for the reply `code`, fatal when a retry cannot change it.
fn refusal(code: u8) -> ProxyFailure {
    let reason = REPLIES
        .get(usize::from(code) - 1)
        .copied()
        .unwrap_or("an unknown reply")
        .to_owned();
    if FATAL_REPLIES.contains(&code) {
        return ProxyFailure::Forbidden(reason);
    }
    ProxyFailure::Refused(reason)
}

fn lost(error: std::io::Error) -> ProxyFailure {
    ProxyFailure::Unreachable(error.into())
}

/// A read or a write after the proxy's first byte: a close or a reset
/// there ends an answer halfway, which only a proxy that is there can do.
fn cut(error: std::io::Error) -> ProxyFailure {
    if error.kind() == std::io::ErrorKind::UnexpectedEof {
        return ProxyFailure::Garbled("ended its answer before its end");
    }
    ProxyFailure::Garbled("broke off its answer")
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
        NAME => usize::from(stream.read_u8().await.map_err(cut)?),
        _ => return Err(ProxyFailure::Garbled("did not answer in SOCKS5")),
    };
    let mut bound = vec![0; length + 2];
    stream.read_exact(&mut bound).await.map_err(cut)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncWriteExt, duplex};

    use super::{Destination, ProxyFailure, handshake};
    use crate::proxy::resetting::Resetting;

    /// The handshake's failure when the proxy's answers are `answers`, then
    /// its end of the stream closes.
    async fn failure_after(answers: &[u8]) -> ProxyFailure {
        let (client, mut proxy) = duplex(1024);
        proxy.write_all(answers).await.expect("the proxy answers");
        proxy.shutdown().await.expect("the proxy closes");
        let destination = Destination::Name("files.example".to_owned());
        match handshake(Box::new(client), &destination, 443).await {
            Ok(_) => panic!("the handshake must fail"),
            Err(failure) => failure,
        }
    }

    #[tokio::test]
    async fn what_the_proxy_cannot_do_is_not_retried() {
        let unsupported_command = failure_after(&[5, 0, 5, 7, 0, 1]).await;
        let unsupported_address = failure_after(&[5, 0, 5, 8, 0, 1]).await;
        let unoffered_method = failure_after(&[5, 2]).await;

        assert!(matches!(unsupported_command, ProxyFailure::Forbidden(_)));
        assert!(matches!(unsupported_address, ProxyFailure::Forbidden(_)));
        assert!(matches!(unoffered_method, ProxyFailure::Forbidden(_)));
    }

    #[tokio::test]
    async fn a_close_before_any_answer_is_unreachable_and_after_one_a_cut_answer() {
        let before = failure_after(&[]).await;
        let within_the_method = failure_after(&[5]).await;
        let within_the_reply = failure_after(&[5, 0, 5]).await;

        assert!(matches!(before, ProxyFailure::Unreachable(_)));
        assert!(matches!(within_the_method, ProxyFailure::Garbled(_)));
        assert!(matches!(within_the_reply, ProxyFailure::Garbled(_)));
    }

    #[tokio::test]
    async fn a_reset_is_unreachable_before_any_answer_and_cuts_one_short_after() {
        let destination = Destination::Name("files.example".to_owned());

        let before = handshake(Box::new(Resetting::after(&[])), &destination, 443).await;
        let within_the_method = handshake(Box::new(Resetting::after(&[5])), &destination, 443).await;
        let within_the_reply = handshake(Box::new(Resetting::after(&[5, 0])), &destination, 443).await;

        assert!(matches!(before, Err(ProxyFailure::Unreachable(_))));
        assert!(matches!(within_the_method, Err(ProxyFailure::Garbled(_))));
        assert!(matches!(within_the_reply, Err(ProxyFailure::Garbled(_))));
    }
}
