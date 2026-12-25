//! Builds the application engine on the real adapters.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use bw_adapter_digest::DigestVerifier;
use bw_adapter_fs::{FsStorage, SystemDrives};
use bw_adapter_http::{HttpProtocol, TrackerClient};
use bw_adapter_os::{Keychain, OsNetEnv};
use bw_app::{AppError, Ports, Settings};
use bw_core::instance::InstanceId;
use bw_core::own_path::OwnPath;
use bw_core::ports::{ClockPort, NetEnvPort, PluginsPort};
use bw_plugin_host::host::{HostConfig, HostPorts, PluginHost, ThreadTicker};
use bw_plugin_host::lifecycle::{Lifecycle, Unavailable};
use bw_rpc::Subscribe;
use bw_runtime::{BroadcastEvents, TokioClock};
use bw_store_sqlite::SqliteStore;

use crate::start_error::ConfigFileRefusal;
use crate::{StartError, layers};

/// The service name the keychain keeps Bitwire's secrets under.
const KEYCHAIN_SERVICE: &str = "Bitwire";

/// The variable that keeps an engine's secrets in memory, when it is
/// `memory`: `.cargo/config.toml` sets it for every process cargo runs, a
/// test and the daemons a test starts, so no test reaches the person's
/// keychain. A test checks that it is set, so a run without it fails.
const KEYCHAIN_VARIABLE: &str = "BITWIRE_KEYCHAIN";

/// What the engine keeps in its data folder.
pub struct Data {
    pub store: SqliteStore,
    pub instance: InstanceId,
}

pub async fn app(
    data: Data,
    download_dir: PathBuf,
    read: layers::Read,
) -> Result<(bw_app::Engine, Subscribe, Option<Arc<Lifecycle>>), StartError> {
    let Data { store, instance } = data;
    let layers::Read { layers, file, .. } = read;
    let clock: Arc<dyn ClockPort> = Arc::new(TokioClock);
    let http = HttpProtocol::new(Arc::clone(&clock)).map_err(|error| StartError::Setup(error.to_string()))?;
    let trackers =
        TrackerClient::new(Arc::clone(&clock)).map_err(|error| StartError::Setup(error.to_string()))?;
    let events = BroadcastEvents::new();
    let subscribe: Subscribe = {
        let events = events.clone();
        Arc::new(move || events.subscribe())
    };
    let store = Arc::new(store);
    let net_env: Arc<dyn NetEnvPort> = Arc::new(OsNetEnv::new());
    let lifecycle = plugins(&store, &clock, &net_env);
    let plugins: Arc<dyn PluginsPort> = match &lifecycle {
        Ok(lifecycle) => Arc::clone(lifecycle) as _,
        Err(reason) => Arc::new(Unavailable::new(reason.clone())),
    };
    let ports = Ports {
        state: store,
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(http)],
        clock,
        events: Arc::new(events),
        net_env,
        verifiers: vec![Arc::new(DigestVerifier::default())],
        credentials: Arc::new(keychain(std::env::var_os(KEYCHAIN_VARIABLE))),
        random: Arc::new(bw_app::SystemRandom),
        plugins,
        trackers: Arc::new(trackers),
        drives: Arc::new(SystemDrives),
        instance,
    };
    let engine = bw_app::Engine::start(ports, Settings::new(download_dir), layers)
        .await
        .map_err(|error| refused(error, file))?;
    Ok((engine, subscribe, lifecycle.ok()))
}

/// The system's keychain, or one in memory where `variable`, the value of
/// [`KEYCHAIN_VARIABLE`], is `memory`.
fn keychain(variable: Option<OsString>) -> Keychain {
    match variable {
        Some(value) if value == "memory" => Keychain::in_memory(KEYCHAIN_SERVICE),
        _ => Keychain::native(KEYCHAIN_SERVICE),
    }
}

/// The start the application refused; one of `config.toml` names `file`.
fn refused(error: AppError, file: OwnPath) -> StartError {
    match error {
        AppError::InvalidInput(reason) => StartError::Settings(reason),
        AppError::InvalidConfigFile(refusal) => StartError::ConfigFile(Box::new(ConfigFileRefusal {
            file,
            at: refusal.at,
            message: refusal.message,
        })),
        AppError::InvalidPolicy(reason) => StartError::Policy(reason),
        error => StartError::Setup(error.logged().to_string()),
    }
}

/// The plugin host on the engine's store, clock, and network state, or
/// why it could not be created.
fn plugins(
    store: &Arc<SqliteStore>,
    clock: &Arc<dyn ClockPort>,
    net: &Arc<dyn NetEnvPort>,
) -> Result<Arc<Lifecycle>, String> {
    let ports = HostPorts {
        state: Arc::clone(store) as _,
        clock: Arc::clone(clock),
        net: Arc::clone(net),
        logs: Arc::default(),
        activity: Arc::default(),
        ticker: Arc::new(ThreadTicker::default()),
    };
    let host = PluginHost::new(HostConfig::default(), ports).map_err(|error| format!("{error:#}"))?;
    let version = semver::Version::parse(env!("CARGO_PKG_VERSION")).map_err(|error| error.to_string())?;
    Ok(Arc::new(Lifecycle::new(host, version)))
}

#[cfg(test)]
mod tests {
    use super::KEYCHAIN_VARIABLE;

    /// Fails closed: a run of the tests without the seam fails here
    /// instead of reaching the person's keychain.
    #[test]
    fn the_tests_keep_their_secrets_in_memory() {
        let value = std::env::var_os(KEYCHAIN_VARIABLE);

        assert_eq!(
            value.as_deref(),
            Some("memory".as_ref()),
            "set in .cargo/config.toml"
        );
    }
}
