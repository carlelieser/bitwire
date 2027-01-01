//! The data-folder lock is taken before anything else is touched, so a
//! second engine fails without rotating the tokens or opening the database.

mod config;
mod config_warning;
mod data_folder;
mod instance;
mod layers;
mod notices;
mod plugins;
mod start_error;
mod token;
mod wiring;

use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use bw_adapter_os::{NoPolicy, OsPolicy, TomlPolicy};
use bw_core::own_path::OwnPath;
use bw_core::paths::{self, Endpoint};
use bw_private::Folder;
use bw_rpc::{Bounds, Listener, ServerConfig};
/// The engine's own database, which a test opens to give an engine jobs.
pub use bw_store_sqlite::SqliteStore;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

pub use self::config::EngineConfig;
pub use self::config_warning::ConfigWarning;
pub use self::data_folder::FolderRefusal;
pub use self::notices::{Listening, OldConfig};
use self::plugins::Plugins;
use self::start_error::io_error;
pub use self::start_error::{ConfigFileRefusal, StartError};

/// A running engine. Dropping it without [`Engine::shutdown`] stops
/// serving abruptly; state is still consistent.
pub struct Engine {
    endpoint: Endpoint,
    app: bw_app::Engine,
    shutdown: watch::Sender<bool>,
    server: JoinHandle<()>,
    plugins: Option<Plugins>,
    data_folder: Folder,
    config_warning: Option<ConfigWarning>,
    data_dir: PathBuf,
    _lock: File,
}

impl Engine {
    pub async fn start(config: EngineConfig) -> Result<Self, StartError> {
        let (data_folder, config) = data_folder::checked(config)?;
        let data_dir = config.data_dir();
        let roots = config.roots();
        let own = roots.data();
        let lock = lock_data_dir(&own)?;
        let layers = layers::read(&config)?;
        let config_warning = ConfigWarning::of(&layers.file, &layers.state);
        let data = open_data(data_dir, &own).await?;
        let (app, events, lifecycle) =
            wiring::app(data, config.download_dir.clone(), data_dir.to_path_buf(), layers).await?;
        let tokens = token::rotate(&own)?;
        let listener = Listener::bind(config.endpoint()).map_err(io_error("listen on", roots.endpoint()))?;
        let record = own.join(paths::ENDPOINT_RECORD);
        token::record_endpoint(record.full(), config.endpoint()).map_err(io_error("write", record))?;
        let shutdown = watch::Sender::new(false);
        let server_config = Arc::new(ServerConfig {
            token: tokens.session,
            capture_token: tokens.capture,
            engine_version: env!("CARGO_PKG_VERSION").to_owned(),
            schema_version: bw_store_sqlite::latest_schema(),
            engine: app.clone(),
            events,
            shutdown: shutdown.clone(),
            clients: watch::Sender::new(0),
            bounds: Bounds::default(),
        });
        let server = tokio::spawn(bw_rpc::serve(listener, server_config));
        Ok(Self {
            endpoint: config.endpoint().clone(),
            app,
            shutdown,
            server,
            plugins: lifecycle.map(Plugins::resume),
            data_folder,
            config_warning,
            data_dir: data_dir.to_path_buf(),
            _lock: lock,
        })
    }

    /// Names no path.
    pub fn data_folder_notice(&self) -> Option<&'static str> {
        (self.data_folder == Folder::Repaired).then_some(data_folder::REPAIRED)
    }

    /// When `config.toml` was read though others may read it and it could not
    /// be made private.
    pub fn config_warning(&self) -> Option<&ConfigWarning> {
        self.config_warning.as_ref()
    }

    pub fn policy_notices(&self) -> Vec<String> {
        let policy = self.app.settings().policy;
        policy.as_ref().map(notices::policy_notices).unwrap_or_default()
    }

    pub fn warnings(&self) -> broadcast::Receiver<String> {
        self.app.warnings()
    }

    /// Whether `telemetry.crash_reports` is on, now and at each change, for
    /// the process running the engine to keep its panic hook in step with.
    pub fn crash_reports(&self) -> watch::Receiver<bool> {
        self.app.crash_reports()
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// The resolved path: where the process running the engine may write.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Returns once a client or the idle timeout asks the engine to stop. The
    /// caller must then call [`Engine::shutdown`]: until then `engine.lock`
    /// stays held, so no other engine can start on the folder.
    pub async fn stop_requested(&self) {
        let mut requested = self.shutdown.subscribe();
        // The sender lives in `self`, so the wait ends only when set.
        let _ = requested.wait_for(|is_set| *is_set).await;
    }

    pub async fn shutdown(mut self) {
        self.stop_serving().await;
        self.app.stop().await;
    }

    /// For an exit forced by a signal or by the system: an owed scrub is left
    /// to the next start.
    pub async fn shutdown_forced(mut self) {
        self.stop_serving().await;
        self.app.stop_forced().await;
    }

    /// A file that stays is logged and the stop goes on.
    async fn stop_serving(&mut self) {
        self.shutdown.send_replace(true);
        let _ = (&mut self.server).await;
        if let Some(plugins) = self.plugins.take() {
            plugins.stop().await;
        }
        for line in token::remove_left(&self.data_dir) {
            self.app.warn(line);
        }
    }
}

async fn open_data(data_dir: &Path, own: &OwnPath) -> Result<wiring::Data, StartError> {
    let database = paths::database(data_dir);
    let store = tokio::task::spawn_blocking(move || SqliteStore::open(&database))
        .await
        .map_err(|error| io_error("open", own.join(paths::DATABASE))(io::Error::other(error)))?
        .map_err(StartError::State)?;
    let instance =
        instance::read_or_create(data_dir).map_err(io_error("write", own.join(paths::INSTANCE)))?;
    Ok(wiring::Data { store, instance })
}

fn lock_data_dir(data_dir: &OwnPath) -> Result<File, StartError> {
    let path = data_dir.join(paths::LOCK);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.full())
        .map_err(io_error("open", path.clone()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(StartError::AlreadyRunning(data_dir.clone())),
        Err(TryLockError::Error(source)) => Err(StartError::Io {
            action: "lock",
            path,
            source,
        }),
    }
}
