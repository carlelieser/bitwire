//! An HTTP `CONNECT` tunnel (RFC 9110 §9.3.6). The proxy always looks
//! up the target's name. Its answer is read to the end of its header
//! and no further, within a bound. A close or a reset before its first
//! byte is an unreachable proxy; after it, an answer cut short.

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use super::failure::ProxyFailure;
use super::link::TunnelIo;

/// The longest answer header read from a proxy.
const MAX_HEAD_BYTES: u64 = 16 * 1024;

/// The tunnel to `authority` (`host:port`), once the proxy answers `2xx`.
pub(super) async fn handshake(
    mut stream: Box<dyn TunnelIo>,
    authority: &str,
) -> Result<Box<dyn TunnelIo>, ProxyFailure> {
    let request = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n\r\n");
    stream.write_all(request.as_bytes()).await.map_err(lost)?;
    stream.flush().await.map_err(lost)?;
    let mut reader = BufReader::new(stream);
    let status_line = read_head(&mut reader).await?;
    match status_of(&status_line) {
        Some(200..=299) => Ok(Box::new(reader)),
        Some(407) => Err(ProxyFailure::SignInNeeded),
        Some(403) => Err(ProxyFailure::Forbidden("it answered 403".to_owned())),
        Some(status) => Err(ProxyFailure::Refused(format!("it answered {status}"))),
        None => Err(ProxyFailure::Garbled("did not answer in HTTP")),
    }
}

fn lost(error: std::io::Error) -> ProxyFailure {
    ProxyFailure::Unreachable(error.into())
}

/// The answer's status line, once the blank line that ends its header
/// is read; bytes after it stay in `reader` for the tunnel.
async fn read_head(reader: &mut BufReader<Box<dyn TunnelIo>>) -> Result<Vec<u8>, ProxyFailure> {
    let mut head = Vec::new();
    let mut status_line = None;
    let mut limited = (&mut *reader).take(MAX_HEAD_BYTES);
    loop {
        let start = head.len();
        let read = match limited.read_until(b'\n', &mut head).await {
            Ok(read) => read,
            Err(error) if head.is_empty() => return Err(lost(error)),
            Err(_) => return Err(ProxyFailure::Garbled("broke off its answer")),
        };
        if head.is_empty() {
            return Err(ProxyFailure::Unreachable(
                "it closed the connection before answering".into(),
            ));
        }
        let line = &head[start..];
        if read == 0 || !line.ends_with(b"\n") {
            return Err(ProxyFailure::Garbled(
                "ended its answer before the end of its header",
            ));
        }
        if status_line.is_none() {
            status_line = Some(line.to_vec());
        } else if line == b"\r\n" || line == b"\n" {
            return Ok(status_line.unwrap_or_default());
        }
    }
}

/// The status of `HTTP/1.x <status> <reason>`.
fn status_of(line: &[u8]) -> Option<u16> {
    let text = std::str::from_utf8(line).ok()?;
    let mut words = text.split_whitespace();
    let version = words.next()?;
    let status = words.next()?;
    let is_http = version.starts_with("HTTP/1.");
    let is_three_digits = status.len() == 3 && status.bytes().all(|byte| byte.is_ascii_digit());
    (is_http && is_three_digits)
        .then(|| status.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

    use super::handshake;
    use crate::proxy::ProxyFailure;
    use crate::proxy::resetting::Resetting;

    #[tokio::test]
    async fn bytes_the_proxy_sends_after_its_header_reach_the_tunnel() {
        let (client, mut proxy) = duplex(1024);
        let answer = b"HTTP/1.1 200 Connection established\r\n\r\nfirst bytes";
        proxy.write_all(answer).await.expect("the proxy answers");

        let mut tunnel = handshake(Box::new(client), "files.example:443")
            .await
            .expect("the tunnel opens");
        drop(proxy);
        let mut first = Vec::new();
        tunnel
            .read_to_end(&mut first)
            .await
            .expect("the tunnel reads to its end");

        assert_eq!(first, b"first bytes");
    }

    #[tokio::test]
    async fn the_request_names_the_target_in_its_line_and_its_host() {
        let (client, mut proxy) = duplex(1024);
        proxy
            .write_all(b"HTTP/1.1 200 OK\r\n\r\n")
            .await
            .expect("the proxy answers");

        let tunnel = handshake(Box::new(client), "files.example:443")
            .await
            .expect("the tunnel opens");
        drop(tunnel);
        let mut sent = Vec::new();
        proxy
            .read_to_end(&mut sent)
            .await
            .expect("the proxy reads the request");

        assert_eq!(
            String::from_utf8_lossy(&sent),
            "CONNECT files.example:443 HTTP/1.1\r\nHost: files.example:443\r\n\r\n"
        );
    }

    #[tokio::test]
    async fn a_close_before_any_answer_is_an_unreachable_proxy() {
        let (client, mut proxy) = duplex(1024);
        proxy.shutdown().await.expect("the proxy closes");

        let failed = handshake(Box::new(client), "files.example:443").await;

        assert!(matches!(failed, Err(ProxyFailure::Unreachable(_))));
    }

    #[tokio::test]
    async fn a_close_after_a_whole_line_is_an_answer_cut_short() {
        let (client, mut proxy) = duplex(1024);
        proxy
            .write_all(b"HTTP/1.1 200 OK\r\n")
            .await
            .expect("the proxy answers");
        proxy.shutdown().await.expect("the proxy closes");

        let failed = handshake(Box::new(client), "files.example:443").await;

        assert!(matches!(failed, Err(ProxyFailure::Garbled(_))));
    }

    #[tokio::test]
    async fn a_reset_is_unreachable_before_any_answer_and_cuts_one_short_after() {
        let before = handshake(Box::new(Resetting::after(b"")), "files.example:443").await;
        let partway = handshake(Box::new(Resetting::after(b"HTTP/1.1 2")), "files.example:443").await;

        assert!(matches!(before, Err(ProxyFailure::Unreachable(_))));
        assert!(matches!(partway, Err(ProxyFailure::Garbled(_))));
    }
}
