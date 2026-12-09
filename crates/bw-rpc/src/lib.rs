//! The engine's JSON-RPC server over local IPC (ARCHITECTURE §9.1–9.2).
//!
//! Every connection must open with `api.hello`, which checks the session
//! token and negotiates the API version before any other call is served.

mod frame;
mod listener;
mod session;

use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncWrite};

pub use listener::Listener;

/// What every connection is checked against.
#[derive(Clone)]
pub struct ServerConfig {
    /// The session token from `rpc.token`.
    pub token: String,
    /// The engine's version, reported by `api.hello`.
    pub engine_version: String,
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
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let mut session = session::Session::new(config);
    while let Some(message) = frame::read(&mut reader).await? {
        if let Some(response) = session.handle(&message) {
            let bytes = serde_json::to_vec(&response).map_err(std::io::Error::other)?;
            frame::write(&mut writer, &bytes).await?;
        }
    }
    Ok(())
}

/// Accepts connections until `shutdown` fires, serving each on its own task.
pub async fn serve(
    mut listener: Listener,
    config: Arc<ServerConfig>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    loop {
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
