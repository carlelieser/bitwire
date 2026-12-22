//! Builds the application engine on the real adapters.

use std::path::PathBuf;
use std::sync::Arc;

use bw_adapter_digest::DigestVerifier;
use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_adapter_os::{Keychain, OsNetEnv};
use bw_app::{AppError, Layers, Ports, Settings};
use bw_core::ports::{ClockPort, DomainEvent};
use bw_rpc::Subscribe;
use bw_runtime::{BroadcastEvents, TokioClock};
use bw_store_sqlite::SqliteStore;
use tokio::sync::broadcast::{self, error::RecvError};

use crate::StartError;

/// The service name the keychain keeps Bitwire's secrets under.
const KEYCHAIN_SERVICE: &str = "Bitwire";

pub async fn app(
    store: SqliteStore,
    download_dir: PathBuf,
    layers: Layers,
) -> Result<(bw_app::Engine, Subscribe), StartError> {
    let clock: Arc<dyn ClockPort> = Arc::new(TokioClock);
    let http = HttpProtocol::new(Arc::clone(&clock)).map_err(|error| StartError::Setup(error.to_string()))?;
    let events = BroadcastEvents::new();
    let subscribe: Subscribe = {
        let events = events.clone();
        Arc::new(move || events.subscribe())
    };
    tokio::spawn(log_notices(events.subscribe()));
    let ports = Ports {
        state: Arc::new(store),
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(http)],
        clock,
        events: Arc::new(events),
        net_env: Arc::new(OsNetEnv::new()),
        verifiers: vec![Arc::new(DigestVerifier::default())],
        credentials: Arc::new(Keychain::native(KEYCHAIN_SERVICE)),
    };
    let engine = bw_app::Engine::start(ports, Settings::new(download_dir), layers)
        .await
        .map_err(|error| match error {
            AppError::InvalidInput(reason) => StartError::Settings(reason),
            AppError::InvalidPolicy(reason) => StartError::Policy(reason),
            error => StartError::Setup(error.to_string()),
        })?;
    Ok((engine, subscribe))
}

/// Writes the engine's notices to its standard error, the engine's log
/// until the rotated logs of ARCHITECTURE §12.2 exist.
async fn log_notices(mut events: broadcast::Receiver<DomainEvent>) {
    loop {
        match events.recv().await {
            Ok(DomainEvent::Notice(notice)) => eprintln!("bitwired: notice: {notice}"),
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}
