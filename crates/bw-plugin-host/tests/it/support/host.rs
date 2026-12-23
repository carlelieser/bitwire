//! A plugin host over the testkit's fakes, with a clock the test moves.

use std::sync::Arc;
use std::time::Duration;

use bw_core::plugin::{Capability, PluginId};
use bw_core::ports::{PluginRecord, PluginStatePort};
use bw_core::time::Timestamp;
use bw_plugin_host::host::bindings::bitwire::plugin::types::RequestContext;
use bw_plugin_host::host::bindings::exports::bitwire::plugin::resolver::{Locator, ResolveRequest};
use bw_plugin_host::host::{Fault, HostConfig, HostPorts, PluginHost, PluginSetup, ResolverInstance};
use bw_plugin_host::logs::{LogLine, PluginLogs};
use bw_plugin_host::package::Package;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState};

use super::{RESOLVER_MANIFEST, bwx};

pub const NOW: Timestamp = Timestamp(1_700_000_000);

pub struct Harness {
    pub host: PluginHost,
    pub clock: Arc<ManualClock>,
    pub state: Arc<MemoryState>,
    pub logs: Arc<PluginLogs>,
}

impl Harness {
    pub fn new() -> Self {
        Self::with_config(HostConfig::default())
    }

    pub fn with_config(config: HostConfig) -> Self {
        let clock = Arc::new(ManualClock::new(NOW));
        let state = Arc::new(MemoryState::default());
        let logs = Arc::new(PluginLogs::default());
        let ports = HostPorts {
            state: state.clone(),
            clock: clock.clone(),
            net: Arc::new(FakeNetEnv::default()),
            logs: logs.clone(),
            activity: Arc::default(),
        };
        let host = PluginHost::new(config, ports).expect("host starts");
        Self {
            host,
            clock,
            state,
            logs,
        }
    }

    /// Starts `component` under the resolver manifest plus `manifest_tail`,
    /// with `grants`; the plugin is stored first, as installing does.
    pub async fn start(
        &self,
        component: &[u8],
        manifest_tail: &str,
        grants: &[Capability],
    ) -> Result<ResolverInstance, Fault> {
        let manifest = format!("{RESOLVER_MANIFEST}\n{manifest_tail}");
        let archive = bwx(&[
            ("bitwire-plugin.toml", manifest.as_bytes()),
            ("plugin.wasm", component),
        ]);
        let package = Package::read(&archive).expect("fixture package reads");
        self.store(&package, &archive).await;
        let compiled = self.host.compile(&package).expect("fixture compiles");
        let setup = PluginSetup {
            id: id(),
            grants: grants.to_vec(),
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

    /// Moves the clock past `timeout` once the call is waiting on it.
    pub async fn expire(&self, timeout: Duration) {
        self.clock
            .sleeping(|sleeper| sleeper.due - sleeper.started == timeout)
            .await;
        self.clock.advance(timeout);
    }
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
