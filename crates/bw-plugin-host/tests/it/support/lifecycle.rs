//! A plugin lifecycle over the testkit's fakes, installing packages from
//! a temporary folder.

use std::path::PathBuf;
use std::sync::Arc;

use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{PluginInstall, PluginRecord, PluginRefusal, PluginStatePort, PluginsPort};
use bw_plugin_host::activity::Activities;
use bw_plugin_host::host::{HostConfig, HostPorts, PluginHost};
use bw_plugin_host::lifecycle::Lifecycle;
use bw_plugin_host::logs::PluginLogs;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState};
use semver::Version;
use tempfile::TempDir;

use super::host::NOW;
use super::ticks::ManualTicker;
use super::{RESOLVER_MANIFEST, bwx};

pub struct Plugins {
    pub lifecycle: Lifecycle,
    pub state: Arc<MemoryState>,
    pub logs: Arc<PluginLogs>,
    pub clock: Arc<ManualClock>,
    folder: TempDir,
}

impl Plugins {
    pub fn new() -> Self {
        Self::over(Arc::new(MemoryState::default()))
    }

    /// A lifecycle on `state`, as an engine restarting on the same store.
    pub fn over(state: Arc<MemoryState>) -> Self {
        Self::reading(state.clone(), state)
    }

    /// A lifecycle reading its plugins through `port`, which `state`
    /// stands behind.
    pub fn reading(port: Arc<dyn PluginStatePort>, state: Arc<MemoryState>) -> Self {
        let logs = Arc::new(PluginLogs::default());
        let clock = Arc::new(ManualClock::new(NOW));
        let ports = HostPorts {
            state: port,
            clock: clock.clone(),
            net: Arc::new(FakeNetEnv::default()),
            logs: logs.clone(),
            activity: Arc::new(Activities::default()),
            ticker: Arc::new(ManualTicker::default()),
        };
        let host = PluginHost::new(HostConfig::default(), ports).expect("host starts");
        Self {
            lifecycle: Lifecycle::new(host, Version::new(1, 0, 0)),
            state,
            logs,
            clock,
            folder: tempfile::tempdir().expect("temporary folder"),
        }
    }

    /// Writes a package of `component` under `manifest` and answers its path.
    pub fn write(&self, manifest: &str, component: &[u8]) -> PathBuf {
        let archive = bwx(&[
            ("bitwire-plugin.toml", manifest.as_bytes()),
            ("plugin.wasm", component),
        ]);
        let path = self.folder.path().join("plugin.bwx");
        std::fs::write(&path, archive).expect("package written");
        path
    }

    /// Inspects and installs `component` under the resolver manifest plus
    /// `tail`, as a client does after the person approved the review.
    pub async fn install(
        &self,
        component: &[u8],
        tail: &str,
    ) -> Result<(PluginId, PluginChange), PluginRefusal> {
        let path = self.write(&format!("{RESOLVER_MANIFEST}\n{tail}"), component);
        let package_hash = self.lifecycle.inspect(path.clone()).await?.package_hash;
        let install = PluginInstall {
            path,
            package_hash,
            can_sideload: true,
        };
        self.lifecycle.install(install).await
    }

    /// Stores `component` as plugin `id`, on, with the resolver manifest,
    /// as an earlier engine left it: nothing runs until resumed.
    pub async fn stored(&self, id: &str, component: &[u8]) -> PluginRecord {
        let manifest = RESOLVER_MANIFEST.replace("dev.example.releases", id);
        let archive = bwx(&[
            ("bitwire-plugin.toml", manifest.as_bytes()),
            ("plugin.wasm", component),
        ]);
        let digest = super::read(&archive).expect("fixture package reads").digest;
        let record = PluginRecord {
            id: id.parse().expect("fixture id"),
            version: "1.2.0".to_owned(),
            manifest,
            digest: digest.to_hex(),
            is_verified: false,
            disabled: None,
            grants: Vec::new(),
            settings: "{}".to_owned(),
            installed_at: NOW,
            updated_at: NOW,
        };
        self.state
            .put_plugin(record.clone(), Some(archive))
            .await
            .expect("plugin stored");
        record
    }

    /// Stores `record` over the one of its id, its package kept.
    pub async fn restored(&self, record: PluginRecord) {
        self.state.put_plugin(record, None).await.expect("plugin stored");
    }
}
