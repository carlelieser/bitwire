use std::fmt;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use bw_core::api::{
    API_VERSION, ClientInfo, HelloParams, HelloResult, Id, MAX_FRAME_LEN, Request, RpcError, Scope,
    frame_header,
};
use bw_core::paths::{self, Endpoint};

mod events;
mod inbox;
pub mod location;
mod methods;
mod peer;
pub mod start;
mod trust;
mod welcome;

pub use events::Event;
pub use peer::{Connection, PeerCheck, ThisUser};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, WriteHalf};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;
pub use trust::Distrust;

use inbox::Inbox;

#[derive(Debug)]
pub enum ClientError {
    /// Failed after the call was sent: the engine may have done it.
    Io(io::Error),
    /// The call never reached the engine, which did not do it.
    NotSent(io::Error),
    Rpc(RpcError),
    Protocol(String),
    /// Not sent; the connection stays.
    TooLarge {
        len: usize,
    },
    /// No reply within the call deadline; the connection stays open.
    Timeout {
        method: String,
    },
}

impl fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) | Self::NotSent(error) => write!(formatter, "connection failed: {error}"),
            Self::Rpc(error) => formatter.write_str(&error.message),
            Self::Protocol(message) => write!(formatter, "bad reply from engine: {message}"),
            Self::TooLarge { len } => write!(
                formatter,
                "the call is {len} bytes, more than the {MAX_FRAME_LEN} one message holds"
            ),
            Self::Timeout { method } => {
                write!(formatter, "the call to {method} got no answer in time")
            }
        }
    }
}

impl std::error::Error for ClientError {}

impl ClientError {
    fn unsent(self) -> Self {
        match self {
            Self::Io(error) => Self::NotSent(error),
            other => other,
        }
    }
}

impl From<io::Error> for ClientError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

/// Calls are matched to replies by id, so a slow call does not hold up a later
/// one (ARCHITECTURE §9.2). A consumer more than 1,024 notifications behind
/// makes calls fail with the connection rather than wait.
pub struct Client {
    writer: Mutex<WriteHalf<Box<dyn Stream>>>,
    inbox: Arc<Inbox>,
    notifications: mpsc::Receiver<Request>,
    reading: JoinHandle<()>,
    next_id: AtomicI64,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.reading.abort();
    }
}

const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_secs(30);
const EXTRA_PER_ADD_INPUT: Duration = Duration::from_secs(2);

/// A call that waits past its deadline fails with [`ClientError::Timeout`].
/// `job.add` gathers facts for every input, so its bound grows with the
/// batch; every other method uses the default.
fn call_deadline(method: &str, params: &Value) -> Duration {
    if method != "job.add" {
        return DEFAULT_CALL_TIMEOUT;
    }
    let inputs = params.get("inputs").and_then(Value::as_array).map_or(0, Vec::len);
    let extra_inputs = u32::try_from(inputs).unwrap_or(u32::MAX);
    DEFAULT_CALL_TIMEOUT + EXTRA_PER_ADD_INPUT * extra_inputs
}

/// Fails with [`Distrust`] unless the folder and file pass the trust check.
pub fn read_token(data_dir: &Path) -> io::Result<String> {
    Ok(trust::read(data_dir, paths::TOKEN)?.trim().to_owned())
}

/// Allows the `capture` scope alone; same check as [`read_token`].
pub fn read_capture_token(data_dir: &Path) -> io::Result<String> {
    Ok(trust::read(data_dir, paths::CAPTURE_TOKEN)?.trim().to_owned())
}

impl Client {
    /// Refuses with [`Distrust::EngineNotYours`], sending nothing, when the
    /// program answering runs as another user.
    pub async fn connect(endpoint: &Endpoint) -> io::Result<Self> {
        Self::connect_checked(endpoint, &ThisUser).await
    }

    pub async fn connect_checked(endpoint: &Endpoint, peers: &impl PeerCheck) -> io::Result<Self> {
        let connection = transport::connect(endpoint).await?;
        if !peers.is_this_users(&connection)? {
            return Err(Distrust::EngineNotYours {
                endpoint: endpoint.clone(),
            }
            .into());
        }
        Ok(Self::over(connection))
    }

    /// True by the time a call is told why the connection closed.
    pub fn is_closed(&self) -> bool {
        self.inbox.is_closed()
    }

    /// Spawns the reader task, so it must be called inside a Tokio runtime.
    pub fn over(stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static) -> Self {
        let stream: Box<dyn Stream> = Box::new(stream);
        let (reader, writer) = tokio::io::split(stream);
        let inbox = Arc::new(Inbox::default());
        let (notified, notifications) = mpsc::channel(inbox::QUEUED_NOTIFICATIONS);
        let reading = tokio::spawn(inbox::read_all(reader, Arc::clone(&inbox), notified));
        Self {
            writer: Mutex::new(writer),
            inbox,
            notifications,
            reading,
            next_id: AtomicI64::new(0),
        }
    }

    pub async fn hello(&mut self, token: &str, client: ClientInfo) -> Result<HelloResult, ClientError> {
        self.open(token, client, None).await
    }

    /// A reply granting any other scope (an engine that does not know `scope`
    /// grants its default) is [`ClientError::Protocol`]: drop the connection.
    pub async fn hello_scoped(
        &mut self,
        token: &str,
        client: ClientInfo,
        scope: Scope,
    ) -> Result<HelloResult, ClientError> {
        let opened = self.open(token, client, Some(scope)).await?;
        if opened.scope != scope {
            let granted = opened.scope;
            return Err(ClientError::Protocol(format!(
                "asked for the {scope:?} scope and was granted {granted:?}"
            )));
        }
        Ok(opened)
    }

    async fn open(
        &mut self,
        token: &str,
        client: ClientInfo,
        scope: Option<Scope>,
    ) -> Result<HelloResult, ClientError> {
        let params = HelloParams {
            token: token.to_owned(),
            client,
            versions: vec![API_VERSION],
            scope,
        };
        let welcome: welcome::Welcome = self.request("api.hello", &params).await?;
        Ok(welcome.into())
    }

    pub async fn request<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
    ) -> Result<R, ClientError> {
        let params =
            serde_json::to_value(params).map_err(|error| ClientError::Protocol(error.to_string()))?;
        let result = self.call(method, params).await?;
        serde_json::from_value(result).map_err(|error| ClientError::Protocol(error.to_string()))
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value, ClientError> {
        let deadline = call_deadline(method, &params);
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let reply = self.inbox.expect(id).map_err(ClientError::unsent)?;
        if let Err(error) = self.send(Request::new(Id::Number(id), method, params)).await {
            self.inbox.forget(id);
            return Err(error.unsent());
        }
        let response = match tokio::time::timeout(deadline, reply).await {
            Err(_) => {
                // Expire the id, so a late reply is dropped rather than
                // closing the connection as unexpected.
                self.inbox.expire(id);
                return Err(ClientError::Timeout {
                    method: method.to_owned(),
                });
            }
            Ok(Err(_)) => return Err(inbox::gone()),
            Ok(Ok(Ok(response))) => response,
            Ok(Ok(Err(error))) => return Err(error),
        };
        match (response.result, response.error) {
            (_, Some(error)) => Err(ClientError::Rpc(error)),
            (Some(result), None) => Ok(result),
            (None, None) => Err(ClientError::Protocol("reply has neither result nor error".into())),
        }
    }

    async fn send(&self, request: Request) -> Result<(), ClientError> {
        let request = serde_json::to_vec(&request).map_err(io::Error::other)?;
        let header = frame_header(request.len()).map_err(|error| ClientError::TooLarge { len: error.len })?;
        let mut writer = self.writer.lock().await;
        writer.write_all(&header).await?;
        writer.write_all(&request).await?;
        writer.flush().await?;
        Ok(())
    }

    pub async fn notification(&mut self) -> Result<Request, ClientError> {
        let next = self.notifications.recv().await;
        next.ok_or_else(|| self.inbox.why_closed())
    }
}

#[cfg(unix)]
mod transport {
    use std::io;

    use bw_core::paths::Endpoint;
    use tokio::net::UnixStream;

    pub async fn connect(endpoint: &Endpoint) -> io::Result<UnixStream> {
        let Endpoint::Socket(path) = endpoint else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "named pipes exist only on Windows",
            ));
        };
        UnixStream::connect(path).await
    }
}

#[cfg(windows)]
mod transport {
    use std::io;
    use std::time::Duration;

    use bw_core::paths::Endpoint;
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

    /// `ERROR_PIPE_BUSY`: every pipe instance is taken; one frees up soon.
    const PIPE_BUSY: i32 = 231;

    pub async fn connect(endpoint: &Endpoint) -> io::Result<NamedPipeClient> {
        let Endpoint::Pipe(name) = endpoint else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Unix sockets are not used on Windows",
            ));
        };
        for _ in 0..50 {
            match ClientOptions::new().open(name) {
                Ok(client) => return Ok(client),
                Err(error) if error.raw_os_error() == Some(PIPE_BUSY) => {
                    tokio::time::sleep(Duration::from_millis(20)).await
                }
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "engine pipe stayed busy"))
    }
}
