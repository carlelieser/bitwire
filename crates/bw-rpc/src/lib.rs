//! The engine's JSON-RPC server over local IPC (ARCHITECTURE §9.1–9.2).

mod add;
mod bounds;
mod capture;
mod catalog;
mod commands;
mod counts;
mod cursor;
mod diagnostics;
mod duplicates;
mod errors;
mod feed;
mod folders;
mod frame;
mod fs;
mod jobs;
mod list;
mod listed;
mod listener;
mod names;
mod openrpc;
mod plugins;
mod queues;
mod request;
mod select;
mod session;
mod settings;

use std::sync::Arc;
use std::time::Duration;

use bw_app::Engine;
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::ports::DomainEvent;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinSet;

pub use bounds::Bounds;
pub use listener::{Accept, Connection, Listener};
pub use openrpc::document as openrpc_document;

pub type Subscribe = Arc<dyn Fn() -> broadcast::Receiver<DomainEvent> + Send + Sync>;

/// A subscriber that fills the writer's queue is told to resync.
pub const OUTBOUND_BUFFER: usize = 256;

const DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// Keeps idle connections from any source bounded (#288).
const HELLO_DEADLINE: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct ServerConfig {
    pub token: String,
    /// Allows `capture` alone; never the session token.
    pub capture_token: String,
    pub engine_version: String,
    pub schema_version: u32,
    pub engine: Engine,
    pub events: Subscribe,
    /// The process that started the server must stop the engine once this is set, to release `engine.lock`.
    pub shutdown: watch::Sender<bool>,
    /// The number of open connections, as `serve` counts them.
    pub clients: watch::Sender<usize>,
    pub bounds: Bounds,
}

impl std::fmt::Debug for ServerConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ServerConfig")
            .field("token", &"<redacted>")
            .field("capture_token", &"<redacted>")
            .field("engine_version", &self.engine_version)
            .finish()
    }
}

pub async fn serve_connection<S>(stream: S, config: Arc<ServerConfig>) -> std::io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let (outbound, mut pending) = mpsc::channel::<Vec<u8>>(config.bounds.outbound_messages);
    let writing = tokio::spawn(async move {
        while let Some(message) = pending.recv().await {
            frame::write(&mut writer, &message).await?;
        }
        Ok::<(), std::io::Error>(())
    });
    let mut session = session::Session::new(config, outbound.clone());
    let read = read_requests(&mut reader, &mut session, &outbound).await;
    drop(session);
    drop(outbound);
    let written = writing.await.map_err(std::io::Error::other)?;
    read.and(written)
}

async fn read_requests<R: AsyncRead + Unpin>(
    reader: &mut R,
    session: &mut session::Session,
    outbound: &mpsc::Sender<Vec<u8>>,
) -> std::io::Result<()> {
    let mut shutdown = session.shutdown();
    let hello_due = tokio::time::sleep(HELLO_DEADLINE);
    tokio::pin!(hello_due);
    loop {
        let message = tokio::select! {
            biased;
            // The session holds the sender, so the wait ends only when set.
            _ = shutdown.wait_for(|is_set| *is_set) => return Ok(()),
            () = &mut hello_due, if !session.is_authenticated() => return Err(hello_missed()),
            message = frame::read(reader) => message?,
        };
        let Some(message) = message else {
            return Ok(());
        };
        let Some(response) = session.handle(&message).await else {
            continue;
        };
        let bytes = frame::response_bytes(&response, session.bounds().max_message_bytes)?;
        if outbound.send(bytes).await.is_err() {
            return Ok(());
        }
    }
}

fn hello_missed() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        format!("the client did not complete api.hello within {HELLO_DEADLINE:?}"),
    )
}

type Outcome = Result<Value, RpcError>;

/// A refusal never quotes the params, as they may hold secrets (ARCHITECTURE §9.2).
fn parse<T: DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    let params = if params.is_null() {
        Value::Object(serde_json::Map::new())
    } else {
        params
    };
    serde_path_to_error::deserialize(params)
        .map_err(|error| params_refused(&error.path().to_string(), &error.inner().to_string()))
}

/// An unknown field is named in `data.path`, so a client that sent a field an
/// older engine lacks learns it was not acted on.
fn params_refused(path: &str, cause: &str) -> RpcError {
    if !cause.starts_with("unknown field `") {
        return RpcError::new(ErrorKind::InvalidParams, invalid_params(path, cause));
    }
    let mut data = ErrorData::of(ErrorKind::InvalidParams);
    data.path = Some(unknown_field_path(path, cause));
    RpcError::with_data(data, "this engine does not take this field")
}

/// Serde's path stops before the field inside an internally tagged enum, so the
/// field is added there.
fn unknown_field_path(path: &str, cause: &str) -> String {
    let field = cause
        .strip_prefix("unknown field `")
        .and_then(|rest| rest.split_once('`'))
        .map(|(field, _)| field);
    match field {
        Some(field) if !path.ends_with(&format!(".{field}")) && path != field => {
            format!("{path}.{field}")
        }
        _ => path.to_owned(),
    }
}

fn invalid_params(path: &str, cause: &str) -> String {
    let missing = cause.strip_prefix("missing field ");
    match (path, missing) {
        (".", Some(field)) => format!("the params lack the field {field}"),
        (".", None) => "the params are not valid".to_owned(),
        (path, Some(field)) => format!("`{path}` lacks the field {field}"),
        (path, None) => format!("`{path}` is not valid"),
    }
}

fn reply(result: &impl Serialize) -> Outcome {
    serde_json::to_value(result).map_err(|error| RpcError::new(ErrorKind::Internal, error.to_string()))
}

/// Sets `config.shutdown` once the engine has been idle for `engine.idle_exit`.
/// The idle wait is polled only between accepts, so no connection is accepted
/// once it is decided; the listener is dropped before the stop is asked, so
/// whoever sees the stop finds no endpoint. Returns once connections have sent
/// what they owe, so the client that asked for the stop hears back.
pub async fn serve(mut listener: impl Accept, config: Arc<ServerConfig>) {
    let mut shutdown = config.shutdown.subscribe();
    let mut connections = JoinSet::new();
    let idle = config.engine.until_idle(config.clients.subscribe());
    tokio::pin!(idle);
    let mut is_idle = false;
    while !is_idle && !*shutdown.borrow_and_update() {
        tokio::select! {
            biased;
            accepted = listener.accept() => {
                let Ok(stream) = accepted else { continue };
                let config = Arc::clone(&config);
                connections.spawn(async move {
                    // A client that breaks framing or hangs up only ends its own connection.
                    let _ = serve_connection(stream, config).await;
                });
            }
            Some(_) = connections.join_next() => {}
            _ = shutdown.changed() => {}
            () = &mut idle => is_idle = true,
        }
        config.clients.send_replace(connections.len());
    }
    drop(listener);
    config.shutdown.send_replace(true);
    let drained = async { while connections.join_next().await.is_some() {} };
    // A client that never reads its answer must not keep the engine running.
    let _ = tokio::time::timeout(DRAIN_TIMEOUT, drained).await;
}
