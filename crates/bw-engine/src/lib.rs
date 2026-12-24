//! Composition root that wires adapters into the application and RPC layers.
//!
//! Boot order matters: the data-folder lock is taken before anything else
//! is touched, so a second engine fails without rotating the token or
//! opening the database.

mod layers;
mod notices;
mod plugins;
mod start_error;
mod token;
mod wiring;

use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use bw_adapter_os::{NoPolicy, OsPolicy, TomlPolicy};
use bw_core::location::{self, Location, Surroundings};
use bw_core::paths::{self, Endpoint};
use bw_core::ports::PolicyPort;
use bw_rpc::{Bounds, Listener, ServerConfig};
/// The engine's own database, which a test opens to give an engine jobs.
pub use bw_store_sqlite::SqliteStore;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

use self::plugins::Plugins;
pub use self::start_error::StartError;

/// Where an engine keeps its files and listens.
#[derive(Clone)]
pub struct EngineConfig {
    pub data_dir: PathBuf,
    pub endpoint: Endpoint,
    /// The built-in default of `storage.default_dir`; must be absolute.
    pub download_dir: PathBuf,
    /// Where `config.toml` is read from.
    pub config_dir: PathBuf,
    /// `--set <key>=<value>`, the settings layer under the managed policy.
    pub settings_flags: Vec<(String, String)>,
    /// The `BITWIRE_*` variables the settings layer reads: the process's own
    /// unless replaced. No other variable is kept.
    pub environment: Vec<(String, OsString)>,
    /// Where the managed policy is read from (ARCHITECTURE §12.4): the
    /// machine's own unless replaced.
    pub policy: Arc<dyn PolicyPort>,
}

/// Names the variables without their values.
impl std::fmt::Debug for EngineConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let variables: Vec<&str> = self.environment.iter().map(|(name, _)| name.as_str()).collect();
        formatter
            .debug_struct("EngineConfig")
            .field("data_dir", &self.data_dir)
            .field("endpoint", &self.endpoint)
            .field("download_dir", &self.download_dir)
            .field("config_dir", &self.config_dir)
            .field("settings_flags", &self.settings_flags)
            .field("environment", &variables)
            .finish_non_exhaustive()
    }
}

impl EngineConfig {
    /// An engine at `location` (`bw_core::location`), under the machine's
    /// managed policy, with the platform's downloads folder as default.
    pub fn at(location: Location) -> Self {
        let download_dir = dirs::download_dir().unwrap_or_else(|| location.data.join("Downloads"));
        Self {
            data_dir: location.data,
            config_dir: location.config,
            endpoint: location.endpoint,
            download_dir,
            settings_flags: Vec::new(),
            environment: layers::settings_variables(std::env::vars_os()),
            policy: Arc::new(OsPolicy::system()),
        }
    }

    /// An engine with everything in `data_dir`, its endpoint included, as
    /// tests and embedders run one; it records where it listens.
    pub fn for_data_dir(data_dir: PathBuf) -> Self {
        let location = location::locate(&Surroundings::default(), Some(&data_dir));
        Self::at(location.expect("a data folder is a location"))
    }

    /// The same engine reading its managed policy from `policy`.
    #[must_use]
    pub fn with_policy(mut self, policy: Arc<dyn PolicyPort>) -> Self {
        self.policy = policy;
        self
    }
}

fn io_error(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> StartError {
    let path = path.to_owned();
    move |source| StartError::Io { action, path, source }
}

/// A running engine. Dropping it without [`Engine::shutdown`] stops
/// serving abruptly; state is still consistent.
pub struct Engine {
    endpoint: Endpoint,
    app: bw_app::Engine,
    shutdown: watch::Sender<bool>,
    server: JoinHandle<()>,
    plugins: Option<Plugins>,
    _lock: File,
}

impl Engine {
    pub async fn start(config: EngineConfig) -> Result<Self, StartError> {
        let data_dir = &config.data_dir;
        create_private_dir(data_dir).map_err(io_error("create", data_dir))?;
        let lock = lock_data_dir(data_dir)?;
        let layers = layers::read(&config)?;
        let database = paths::database(data_dir);
        let store = tokio::task::spawn_blocking(move || SqliteStore::open(&database))
            .await
            .map_err(|error| StartError::Io {
                action: "open",
                path: paths::database(data_dir),
                source: io::Error::other(error),
            })?
            .map_err(StartError::State)?;
        let (app, events, lifecycle) = wiring::app(store, config.download_dir.clone(), layers).await?;
        let token = token::rotate(data_dir).map_err(io_error("write", &paths::token(data_dir)))?;
        let listener = Listener::bind(&config.endpoint)
            .map_err(io_error("listen on", &endpoint_path(&config.endpoint)))?;
        let record = paths::endpoint_record(data_dir);
        token::record_endpoint(&record, &config.endpoint).map_err(io_error("write", &record))?;
        let shutdown = watch::Sender::new(false);
        let server_config = Arc::new(ServerConfig {
            token,
            engine_version: env!("CARGO_PKG_VERSION").to_owned(),
            engine: app.clone(),
            events,
            shutdown: shutdown.clone(),
            bounds: Bounds::default(),
        });
        let server = tokio::spawn(bw_rpc::serve(listener, server_config));
        Ok(Self {
            endpoint: config.endpoint,
            app,
            shutdown,
            server,
            plugins: lifecycle.map(Plugins::resume),
            _lock: lock,
        })
    }

    /// What the engine left out of the managed policy, one line each, for
    /// the process that runs it to log.
    pub fn policy_notices(&self) -> Vec<String> {
        let policy = self.app.settings().policy;
        policy.as_ref().map(notices::policy_notices).unwrap_or_default()
    }

    /// The engine's warnings from now on, one line each, for the process
    /// that runs it to log.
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

    /// Returns once the engine is asked to stop: by a client
    /// (`engine.shutdown`), or by itself once idle for `engine.idle_exit`
    /// (ARCHITECTURE §2). Either way the server stops listening, and the
    /// caller must then call [`Engine::shutdown`]: until then `engine.lock`
    /// stays held with no endpoint, so no other engine can start on the
    /// folder.
    pub async fn stop_requested(&self) {
        let mut requested = self.shutdown.subscribe();
        // The sender lives in `self`, so the wait ends only when set.
        let _ = requested.wait_for(|is_set| *is_set).await;
    }

    /// Stops accepting connections, checkpoints and closes every running
    /// job, and releases the data folder.
    pub async fn shutdown(self) {
        self.shutdown.send_replace(true);
        let _ = self.server.await;
        if let Some(plugins) = self.plugins {
            plugins.stop().await;
        }
        self.app.stop().await;
    }
}

fn endpoint_path(endpoint: &Endpoint) -> PathBuf {
    match endpoint {
        Endpoint::Socket(path) => path.clone(),
        Endpoint::Pipe(name) => PathBuf::from(name),
    }
}

fn lock_data_dir(data_dir: &Path) -> Result<File, StartError> {
    let path = paths::lock(data_dir);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(io_error("open", &path))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(StartError::AlreadyRunning(data_dir.to_owned())),
        Err(TryLockError::Error(source)) => Err(StartError::Io {
            action: "lock",
            path,
            source,
        }),
    }
}

fn create_private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
