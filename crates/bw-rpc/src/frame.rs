use std::io;

use bw_core::api::{
    ErrorData, ErrorKind, InternalReason, Response, RpcError, SizeExceeded, frame_header, frame_len,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The next message, or `None` when the peer closed between messages.
pub async fn read<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut header = [0; 4];
    match reader.read_exact(&mut header).await {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let len = frame_len(header).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let mut message = vec![0; len];
    reader.read_exact(&mut message).await?;
    Ok(Some(message))
}

pub async fn write<W: AsyncWrite + Unpin>(writer: &mut W, message: &[u8]) -> io::Result<()> {
    let header =
        frame_header(message.len()).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    writer.write_all(&header).await?;
    writer.write_all(message).await?;
    writer.flush().await
}

/// `response` as one message of at most `max_bytes`. A reply too large
/// for one is answered with an error in its place, so no reply breaks the
/// connection.
pub fn response_bytes(response: &Response, max_bytes: usize) -> io::Result<Vec<u8>> {
    let bytes = serde_json::to_vec(response).map_err(io::Error::other)?;
    if bytes.len() <= max_bytes {
        return Ok(bytes);
    }
    let message = format!(
        "the reply would be {} bytes, more than the {max_bytes} one message holds",
        bytes.len()
    );
    let mut data = ErrorData::of(ErrorKind::Internal);
    data.reason = Some(InternalReason::ReplyTooLarge);
    data.size = Some(SizeExceeded {
        bytes: wire_bytes(bytes.len()),
        max_bytes: wire_bytes(max_bytes),
    });
    let error = RpcError::with_data(data, message);
    serde_json::to_vec(&Response::failure(response.id.clone(), error)).map_err(io::Error::other)
}

fn wire_bytes(bytes: usize) -> u64 {
    u64::try_from(bytes).unwrap_or(u64::MAX)
}
