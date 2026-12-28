//! The browser's own framing: a 4-byte length in native byte order, then
//! UTF-8 JSON. The engine's framing is big-endian and a different size bound.

use std::io;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::protocol::{MAX_FRAME_BYTES, Request};

#[derive(Debug)]
pub enum WriteError {
    Io(io::Error),
    TooLarge(usize),
}

pub async fn read<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<Option<Request>> {
    let mut header = [0; 4];
    match reader.read_exact(&mut header).await {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let len = usize::try_from(u32::from_ne_bytes(header)).unwrap_or(usize::MAX);
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the frame would be {len} bytes, more than the {MAX_FRAME_BYTES} one holds"),
        ));
    }
    let mut body = vec![0; len];
    reader.read_exact(&mut body).await?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
}

pub async fn write<W: AsyncWrite + Unpin>(writer: &mut W, reply: &Value) -> Result<(), WriteError> {
    let body = serde_json::to_vec(reply)
        .map_err(|error| WriteError::Io(io::Error::new(io::ErrorKind::InvalidData, error)))?;
    if body.len() > MAX_FRAME_BYTES {
        return Err(WriteError::TooLarge(body.len()));
    }
    let len = u32::try_from(body.len()).unwrap_or(u32::MAX);
    writer
        .write_all(&len.to_ne_bytes())
        .await
        .map_err(WriteError::Io)?;
    writer.write_all(&body).await.map_err(WriteError::Io)?;
    writer.flush().await.map_err(WriteError::Io)
}
