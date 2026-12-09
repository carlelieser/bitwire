//! A client for the engine's local JSON-RPC interface, used by the CLI,
//! the native-messaging host, and tests.

use std::fmt;
use std::io;
use std::path::Path;

use bw_core::api::{
    API_VERSION, ClientInfo, HelloParams, HelloResult, Id, Request, Response, RpcError, frame_header,
    frame_len,
};
use bw_core::paths::{self, Endpoint};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Debug)]
pub enum ClientError {
    Io(io::Error),
    /// The engine answered with an error.
    Rpc(RpcError),
    /// The engine's reply was not valid for the request.
    Protocol(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "connection failed: {error}"),
            Self::Rpc(error) => write!(formatter, "engine error {}: {}", error.code, error.message),
            Self::Protocol(message) => write!(formatter, "bad reply from engine: {message}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<io::Error> for ClientError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub struct Client {
    stream: Box<dyn Stream>,
    next_id: i64,
}

/// Reads the session token the engine wrote to its data folder.
pub fn read_token(data_dir: &Path) -> io::Result<String> {
    Ok(std::fs::read_to_string(paths::token(data_dir))?.trim().to_owned())
}

impl Client {
    pub async fn connect(endpoint: &Endpoint) -> io::Result<Self> {
        Ok(Self {
            stream: transport::connect(endpoint).await?,
            next_id: 0,
        })
    }

    /// Opens the session; required before any other call.
    pub async fn hello(&mut self, token: &str, client: ClientInfo) -> Result<HelloResult, ClientError> {
        let params = HelloParams {
            token: token.to_owned(),
            client,
            versions: vec![API_VERSION],
        };
        let params =
            serde_json::to_value(params).map_err(|error| ClientError::Protocol(error.to_string()))?;
        let result = self.call("api.hello", params).await?;
        serde_json::from_value(result).map_err(|error| ClientError::Protocol(error.to_string()))
    }

    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        self.next_id += 1;
        let id = Id::Number(self.next_id);
        let request =
            serde_json::to_vec(&Request::new(id.clone(), method, params)).map_err(io::Error::other)?;
        let header =
            frame_header(request.len()).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        self.stream.write_all(&header).await?;
        self.stream.write_all(&request).await?;
        self.stream.flush().await?;
        let response = self.receive().await?;
        if response.id.as_ref() != Some(&id) {
            return Err(ClientError::Protocol(format!(
                "expected a reply to {id:?}, got {:?}",
                response.id
            )));
        }
        match (response.result, response.error) {
            (_, Some(error)) => Err(ClientError::Rpc(error)),
            (Some(result), None) => Ok(result),
            (None, None) => Err(ClientError::Protocol("reply has neither result nor error".into())),
        }
    }

    async fn receive(&mut self) -> Result<Response, ClientError> {
        let mut header = [0; 4];
        self.stream.read_exact(&mut header).await?;
        let len = frame_len(header).map_err(|error| ClientError::Protocol(error.to_string()))?;
        let mut body = vec![0; len];
        self.stream.read_exact(&mut body).await?;
        serde_json::from_slice(&body).map_err(|error| ClientError::Protocol(error.to_string()))
    }
}

#[cfg(unix)]
mod transport {
    use std::io;

    use bw_core::paths::Endpoint;
    use tokio::net::UnixStream;

    use super::Stream;

    pub async fn connect(endpoint: &Endpoint) -> io::Result<Box<dyn Stream>> {
        let Endpoint::Socket(path) = endpoint else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "named pipes exist only on Windows",
            ));
        };
        Ok(Box::new(UnixStream::connect(path).await?))
    }
}

#[cfg(windows)]
mod transport {
    use std::io;
    use std::time::Duration;

    use bw_core::paths::Endpoint;
    use tokio::net::windows::named_pipe::ClientOptions;

    use super::Stream;

    /// `ERROR_PIPE_BUSY`: every pipe instance is taken; one frees up soon.
    const PIPE_BUSY: i32 = 231;

    pub async fn connect(endpoint: &Endpoint) -> io::Result<Box<dyn Stream>> {
        let Endpoint::Pipe(name) = endpoint else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Unix sockets are not used on Windows",
            ));
        };
        for _ in 0..50 {
            match ClientOptions::new().open(name) {
                Ok(client) => return Ok(Box::new(client)),
                Err(error) if error.raw_os_error() == Some(PIPE_BUSY) => {
                    tokio::time::sleep(Duration::from_millis(20)).await
                }
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "engine pipe stayed busy"))
    }
}
