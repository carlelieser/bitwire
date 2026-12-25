//! The engine's JSON-RPC server over local IPC (ARCHITECTURE §9.1–9.2).
//!
//! Every connection must open with `api.hello`, which checks the session
//! token and negotiates the API version before any other call is served.

mod add;
mod bounds;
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

/// A new receiver of the engine's domain events.
pub type Subscribe = Arc<dyn Fn() -> broadcast::Receiver<DomainEvent> + Send + Sync>;

/// Responses and notifications waiting for the writer; a subscriber that
/// fills it falls behind and is told to resync.
pub const OUTBOUND_BUFFER: usize = 256;

/// How long a stopping server waits for calls in progress and for clients
/// to take their answers.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// How long a connection has to complete `api.hello` before the server
/// closes it, so idle connections from any source stay bounded (#288).
const HELLO_DEADLINE: Duration = Duration::from_secs(10);

/// What every connection is checked against.
#[derive(Clone)]
pub struct ServerConfig {
    /// The session token from `rpc.token`, which allows every scope.
    pub token: String,
    /// The capture token from `rpc.capture.token`, which allows `capture`
    /// alone; never the session token.
    pub capture_token: String,
    /// The engine's version, reported by `api.hello`.
    pub engine_version: String,
    /// The schema of the engine's database, which an opened store is at.
    pub schema_version: u32,
    pub engine: Engine,
    pub events: Subscribe,
    /// Set by `engine.shutdown`, and by `serve` once the engine has been
    /// idle for `engine.idle_exit`; `serve` stops on it. The process that
    /// started the server watches it and must then stop the engine, which
    /// releases `engine.lock`.
    pub shutdown: watch::Sender<bool>,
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

/// Serves one connection until the client hangs up or breaks framing, or
/// the engine is asked to stop.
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

/// Reads a method's params. A refusal names where they went wrong and never
/// quotes them, as they may hold secrets (ARCHITECTURE §9.2).
fn parse<T: DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    let params = if params.is_null() {
        Value::Object(serde_json::Map::new())
    } else {
        params
    };
    serde_path_to_error::deserialize(params)
        .map_err(|error| params_refused(&error.path().to_string(), &error.inner().to_string()))
}

/// The refusal of params that went wrong at `path`. A field this engine
/// does not know is named where it was given, in `data.path` (the path
/// ends at it), so a client that sent a field an older engine lacks learns
/// it was not acted on.
fn params_refused(path: &str, cause: &str) -> RpcError {
    if !cause.starts_with("unknown field `") {
        return RpcError::new(ErrorKind::InvalidParams, invalid_params(path, cause));
    }
    let mut data = ErrorData::of(ErrorKind::InvalidParams);
    data.path = Some(unknown_field_path(path, cause));
    RpcError::with_data(data, "this engine does not take this field")
}

/// The path to the unknown field `cause` names. Serde's path stops before
/// it inside an internally tagged enum, which is read whole first, so the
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

/// What a refusal of params says: where they went wrong, and which field
/// is missing when one is, as that names only the schema.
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

/// Accepts connections until `config.shutdown` is set, serving each on its
/// own task, and sets it once the engine has been idle for
/// `engine.idle_exit`. Each connection counts as a client from the moment
/// it is accepted until its task ends, and the idle wait is polled only
/// here, between accepts, so no connection is accepted once it is decided;
/// the listener is dropped before the stop is asked, so a client still
/// connecting then is refused, and whoever sees the stop finds no endpoint.
/// Returns once the connections have sent what they owe, so the client that
/// asked for the stop hears back before the process ends.
pub async fn serve(mut listener: impl Accept, config: Arc<ServerConfig>) {
    let mut shutdown = config.shutdown.subscribe();
    let mut connections = JoinSet::new();
    let clients = watch::Sender::new(0);
    let idle = config.engine.until_idle(clients.subscribe());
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
        clients.send_replace(connections.len());
    }
    drop(listener);
    config.shutdown.send_replace(true);
    let drained = async { while connections.join_next().await.is_some() {} };
    // A client that never reads its answer must not keep the engine running.
    let _ = tokio::time::timeout(DRAIN_TIMEOUT, drained).await;
}
