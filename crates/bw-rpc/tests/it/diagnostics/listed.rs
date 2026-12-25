//! A plugin host with two plugins installed, listed out of id order, each
//! with a name, a description, a publisher, and pages that no report may
//! hold.

use std::path::PathBuf;

use async_trait::async_trait;
use bw_core::api::plugin::{PluginInspectResult, PluginLogsResult, PluginStatus, PluginView, Publisher};
use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{Grant, PluginInstall, PluginRefusal, PluginsPort};
use bw_testkit::fakes::NoPlugins;

/// Texts of the listed plugins other than their ids and versions.
pub const KEPT_OUT: [&str; 4] = [
    "Sentinel Name",
    "sentinel-desc",
    "Sentinel Pub",
    "sentinel.example",
];

#[derive(Default)]
pub struct Listed(NoPlugins);

fn plugin(id: &str, version: &str, status: PluginStatus) -> PluginView {
    PluginView {
        id: id.to_owned(),
        name: "Sentinel Name".to_owned(),
        version: version.to_owned(),
        description: "sentinel-desc".to_owned(),
        publisher: Some(Publisher {
            name: "Sentinel Pub".to_owned(),
            is_verified: false,
        }),
        homepage: Some("https://sentinel.example/home".to_owned()),
        license: None,
        status,
        is_sideloaded: true,
        has_ui: false,
        capabilities: Vec::new(),
    }
}

#[async_trait]
impl PluginsPort for Listed {
    async fn inspect(&self, path: PathBuf) -> Result<PluginInspectResult, PluginRefusal> {
        self.0.inspect(path).await
    }

    async fn install(&self, install: PluginInstall) -> Result<(PluginId, PluginChange), PluginRefusal> {
        self.0.install(install).await
    }

    async fn uninstall(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        self.0.uninstall(id).await
    }

    async fn enable(&self, id: &PluginId) -> Result<PluginChange, PluginRefusal> {
        self.0.enable(id).await
    }

    async fn disable(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        self.0.disable(id).await
    }

    async fn set_grant(&self, id: &PluginId, grant: Grant) -> Result<PluginChange, PluginRefusal> {
        self.0.set_grant(id, grant).await
    }

    async fn list(&self) -> Result<Vec<PluginView>, PluginRefusal> {
        Ok(vec![
            plugin("dev.example.second", "0.3.1", PluginStatus::Enabled),
            plugin("dev.example.first", "1.2.0", PluginStatus::Faulted),
        ])
    }

    async fn logs(&self, id: &PluginId) -> Result<PluginLogsResult, PluginRefusal> {
        self.0.logs(id).await
    }
}
