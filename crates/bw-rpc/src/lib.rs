//! The engine's JSON-RPC server over local IPC (ARCHITECTURE §9.1–9.2).
//!
//! Every connection must open with `api.hello`, which checks the session
//! token and negotiates the API version before any other call is served.

mod catalog;
mod commands;
mod feed;
mod frame;
mod jobs;
mod listener;
mod openrpc;
mod queues;
mod select;
mod session;
mod settings;

use std::sync::Arc;

use bw_app::Engine;
use bw_core::api::{ErrorKind, RpcError};
use bw_core::ports::DomainEvent;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{broadcast, mpsc, watch};

pub use listener::Listener;
pub use openrpc::document as openrpc_document;

/// A new receiver of the engine's domain events.
pub type Subscribe = Arc<dyn Fn() -> broadcast::Receiver<DomainEvent> + Send + Sync>;

/// Responses and notifications waiting for the writer; a subscriber that
/// fills it falls behind and is told to resync.
const OUTBOUND_BUFFER: usize = 256;

/// What every connection is checked against.
#[derive(Clone)]
pub struct ServerConfig {
    /// The session token from `rpc.token`.
    pub token: String,
    /// The engine's version, reported by `api.hello`.
    pub engine_version: String,
    pub engine: Engine,
    pub events: Subscribe,
    /// Set by `engine.shutdown`; `serve` stops on it, and the process
    /// that started the server watches it.
    pub shutdown: watch::Sender<bool>,
}

impl std::fmt::Debug for ServerConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ServerConfig")
            .field("token", &"<redacted>")
            .field("engine_version", &self.engine_version)
            .finish()
    }
}

/// Serves one connection until the client hangs up or breaks framing.
pub async fn serve_connection<S>(stream: S, config: Arc<ServerConfig>) -> std::io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let (outbound, mut pending) = mpsc::channel::<Vec<u8>>(OUTBOUND_BUFFER);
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
    while let Some(message) = frame::read(reader).await? {
        let Some(response) = session.handle(&message).await else {
            continue;
        };
        let bytes = serde_json::to_vec(&response).map_err(std::io::Error::other)?;
        if outbound.send(bytes).await.is_err() {
            return Ok(());
        }
    }
    Ok(())
}

type Outcome = Result<Value, RpcError>;

fn parse<T: DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    let params = if params.is_null() {
        Value::Object(serde_json::Map::new())
    } else {
        params
    };
    serde_json::from_value(params).map_err(|error| RpcError::new(ErrorKind::InvalidParams, error.to_string()))
}

fn reply(result: &impl Serialize) -> Outcome {
    serde_json::to_value(result).map_err(|error| RpcError::new(ErrorKind::Internal, error.to_string()))
}

/// Accepts connections until `config.shutdown` is set, serving each on its
/// own task.
pub async fn serve(mut listener: Listener, config: Arc<ServerConfig>) {
    let mut shutdown = config.shutdown.subscribe();
    loop {
        if *shutdown.borrow_and_update() {
            return;
        }
        tokio::select! {
            accepted = listener.accept() => {
                let Ok(stream) = accepted else { continue };
                let config = Arc::clone(&config);
                tokio::spawn(async move {
                    // A client that breaks framing or hangs up only ends its own connection.
                    let _ = serve_connection(stream, config).await;
                });
            }
            _ = shutdown.changed() => return,
        }
    }
}
