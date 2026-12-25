//! A request written straight to a connection, for a test that holds the
//! stream itself rather than a [`super::Peer`].

use bw_core::api::{Id, Request, frame_header};
use serde_json::Value;
use tokio::io::{AsyncWrite, AsyncWriteExt};

/// Writes one call to `method`, framed; its answer is left unread.
pub async fn send<W: AsyncWrite + Unpin>(client: &mut W, method: &str, params: Value) {
    let request = serde_json::to_vec(&Request::new(Id::Number(1), method, params)).expect("request");
    let header = frame_header(request.len()).expect("a small message");
    client.write_all(&header).await.expect("write");
    client.write_all(&request).await.expect("write");
}
