//! A plugin host over the testkit's fakes, with a clock the test moves.

use std::sync::Arc;
use std::time::Duration;

use bw_core::plugin::{Capability, PluginId};
use bw_core::ports::{PluginRecord, PluginStatePort};
use bw_core::time::Timestamp;
use bw_plugin_host::activity::Activities;
use bw_plugin_host::broker::Grants;
use bw_plugin_host::host::bindings::bitwire::plugin::types::RequestContext;
use bw_plugin_host::host::bindings::exports::bitwire::plugin::resolver::{Locator, ResolveRequest};
use bw_plugin_host::host::{Fault, HostConfig, HostPorts, PluginHost, PluginSetup, ResolverInstance};
use bw_plugin_host::logs::{LogLine, PluginLogs};
use bw_plugin_host::package::Package;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState};

use super::ticks::ManualTicker;
use super::watched_state::{Hold, WatchedState};
use super::{RESOLVER_MANIFEST, bwx};

pub const NOW: Timestamp = Timestamp(1_700_000_000);

pub struct Harness {
    pub host: PluginHost,
    pub clock: Arc<ManualClock>,
    pub state: Arc<MemoryState>,
    pub logs: Arc<PluginLogs>,
    /// The store's gate, which every `kv.get` waits at.
    pub gate: Arc<WatchedState>,
    /// The host's epoch ticker, moved only by the test.
    pub ticks: ManualTicker,
    /// The host's record of each plugin's calls and faults.
    pub activity: Arc<Activities>,
}

impl Harness {
    pub fn new() -> Self {
        Self::with_config(HostConfig::default())
    }

    pub fn with_config(config: HostConfig) -> Self {
        Self::built(config, false)
    }

    /// A harness whose plugins' `kv.get` waits at [`Harness::gate`].
    pub fn gated() -> Self {
        Self::built(HostConfig::default(), true)
    }

    fn built(config: HostConfig, is_gated: bool) -> Self {
        let clock = Arc::new(ManualClock::new(NOW));
        let state = Arc::new(MemoryState::default());
        let logs = Arc::new(PluginLogs::default());
        let hold = if is_gated { Hold::KvReads } else { Hold::Nothing };
        let gate = Arc::new(WatchedState::new(state.clone(), hold));
        let ticks = ManualTicker::default();
        let activity = Arc::new(Activities::default());
        let ports = HostPorts {
            state: gate.clone(),
            clock: clock.clone(),
            net: Arc::new(FakeNetEnv::default()),
            logs: logs.clone(),
            activity: activity.clone(),
            ticker: Arc::new(ticks.clone()),
        };
        let host = PluginHost::new(config, ports).expect("host starts");
        Self {
            host,
            clock,
            state,
            logs,
            gate,
            ticks,
            activity,
        }
    }

    /// Whether `component` reads as a package and compiles, or why not.
    pub fn compile(&self, component: &[u8]) -> Result<(), String> {
        let archive = bwx(&[
            ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
            ("plugin.wasm", component),
        ]);
        let package = super::read(&archive).map_err(|error| error.to_string())?;
        self.host
            .compile(&package)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// Starts `component` under the resolver manifest plus `manifest_tail`,
    /// with `grants`; the plugin is stored first, as installing does.
    pub async fn start(
        &self,
        component: &[u8],
        manifest_tail: &str,
        grants: &[Capability],
    ) -> Result<ResolverInstance, Fault> {
        self.start_granted(component, manifest_tail, &Grants::new(grants))
            .await
    }

    /// [`Harness::start`] with grants the test keeps, to revoke one.
    pub async fn start_granted(
        &self,
        component: &[u8],
        manifest_tail: &str,
        grants: &Grants,
    ) -> Result<ResolverInstance, Fault> {
        let manifest = format!("{RESOLVER_MANIFEST}\n{manifest_tail}");
        let archive = bwx(&[
            ("bitwire-plugin.toml", manifest.as_bytes()),
            ("plugin.wasm", component),
        ]);
        let package = super::read(&archive).expect("fixture package reads");
        self.store(&package, &archive).await;
        let compiled = self.host.compile(&package).expect("fixture compiles");
        let setup = PluginSetup {
            id: id(),
            grants: grants.clone(),
            settings: "{}".to_owned(),
        };
        ResolverInstance::start(&self.host, &compiled, &setup).await
    }

    async fn store(&self, package: &Package, archive: &[u8]) {
        let record = PluginRecord {
            id: id(),
            version: "1.2.0".to_owned(),
            manifest: String::new(),
            digest: package.digest.to_hex(),
            is_verified: false,
            disabled: None,
            grants: Vec::new(),
            settings: "{}".to_owned(),
            installed_at: NOW,
            updated_at: NOW,
        };
        self.state
            .put_plugin(record, Some(archive.to_vec()))
            .await
            .expect("plugin stored");
    }

    pub fn log(&self) -> Vec<LogLine> {
        self.logs.lines(&id())
    }
}

/// Moves `clock` past `timeout`, which a call must already wait on: with
/// no such sleep pending, the timeout was never armed, and the test fails
/// at once rather than wait for it.
pub fn expire(clock: &ManualClock, timeout: Duration) {
    let is_armed = clock
        .sleepers()
        .iter()
        .any(|sleeper| sleeper.due - sleeper.started == timeout);
    assert!(is_armed, "no call waits on a {timeout:?} timeout");
    clock.advance(timeout);
}

pub fn id() -> PluginId {
    "dev.example.releases".parse().expect("fixture id")
}

pub fn request() -> ResolveRequest {
    ResolveRequest {
        extension: "releases".to_owned(),
        input: Locator::Url("https://github.com/o/r/releases/latest".to_owned()),
        context: RequestContext {
            headers: Vec::new(),
            referrer: None,
            user_agent: None,
            answers: Vec::new(),
            extra: Vec::new(),
        },
        probed_mime: None,
        depth: 0,
        extra: Vec::new(),
    }
}
