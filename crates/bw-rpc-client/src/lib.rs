//! A client for the engine's local JSON-RPC interface, used by the CLI,
//! the native-messaging host, and tests.

use std::fmt;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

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
    /// The connection failed once the call was sent: the engine may have
    /// done it.
    Io(io::Error),
    /// The connection had closed, or failed as the call was written: the
    /// call never reached the engine, which did not do it.
    NotSent(io::Error),
    /// The engine answered with an error.
    Rpc(RpcError),
    /// The engine's reply was not valid for the request.
    Protocol(String),
    /// The call is larger than one message holds: it was not sent, and the
    /// connection stays.
    TooLarge { len: usize },
}

/// A refusal reads as the engine's message alone; its code and data stay in
/// the [`RpcError`].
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
        }
    }
}

impl std::error::Error for ClientError {}

impl ClientError {
    /// As this error, for a call that never reached the engine.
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

/// A connection to the engine. Calls may be made at once from several
/// tasks: each waits for the reply with its own id, so a slow call does not
/// hold up one made after it, as the engine answers some calls apart from
/// the rest (ARCHITECTURE §9.2). At most 1,024 notifications wait to be
/// read; a consumer that falls further behind slows the connection, and
/// a call made then fails with the connection rather than wait.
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

/// Reads the session token the engine wrote to its data folder, once the
/// folder and the file pass a client's check ([`Distrust`]).
pub fn read_token(data_dir: &Path) -> io::Result<String> {
    Ok(trust::read(data_dir, paths::TOKEN)?.trim().to_owned())
}

/// Reads the capture token the engine wrote to its data folder, which
/// allows the `capture` scope alone, passing the same check as
/// [`read_token`].
pub fn read_capture_token(data_dir: &Path) -> io::Result<String> {
    Ok(trust::read(data_dir, paths::CAPTURE_TOKEN)?.trim().to_owned())
}

impl Client {
    /// A connection to the engine at `endpoint`, refused with
    /// [`Distrust::EngineNotYours`] when the program answering there runs
    /// as another user: then nothing is sent.
    pub async fn connect(endpoint: &Endpoint) -> io::Result<Self> {
        Self::connect_checked(endpoint, &ThisUser).await
    }

    /// As [`Client::connect`], asking `peers` whose the program answering
    /// is, before anything is written to it.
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

    /// Whether the connection has closed: its reader has ended, for any
    /// reason, and every call on it fails. True by the time a call is told
    /// why it closed.
    pub fn is_closed(&self) -> bool {
        self.inbox.is_closed()
    }

    /// A client on an already-open connection, such as an in-memory pipe.
    /// Reads the connection on a task of its own, so it must be made
    /// inside a Tokio runtime.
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

    /// Opens the session; required before any other call. An engine of an
    /// earlier build may answer without `methods`: it lists none then.
    pub async fn hello(&mut self, token: &str, client: ClientInfo) -> Result<HelloResult, ClientError> {
        self.open(token, client, None).await
    }

    /// Opens the session asking for `scope`, which the engine grants only
    /// if `token` may be granted it. A reply granting any other scope, as an
    /// engine that does not know `scope` grants its default, is
    /// [`ClientError::Protocol`]: drop the connection then.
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

    /// One call with typed params and result.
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
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let reply = self.inbox.expect(id).map_err(ClientError::unsent)?;
        if let Err(error) = self.send(Request::new(Id::Number(id), method, params)).await {
            self.inbox.forget(id);
            return Err(error.unsent());
        }
        let response = reply.await.map_err(|_| inbox::gone())??;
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

    /// The next notification, waiting for one if none is queued.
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
