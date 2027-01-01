//! `plugin.*` over the wire (PLUGINS §7.5, §8).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::support::Peer;
use async_trait::async_trait;
use bw_core::api::ErrorKind;
use bw_core::api::plugin::{PluginInspectResult, PluginLogsResult, PluginView};
use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{Grant, PluginInstall, PluginRefusal, PluginRefusalKind, PluginsPort};
use bw_testkit::fakes::NoPlugins;
use serde_json::json;

const ID: &str = "dev.example.releases";

/// Installs whatever it is given; refuses to grant `exec`.
#[derive(Default)]
struct Accepting {
    installs: Mutex<Vec<PluginInstall>>,
}

fn id() -> PluginId {
    ID.parse().expect("plugin id")
}

#[async_trait]
impl PluginsPort for Accepting {
    async fn inspect(&self, _path: PathBuf) -> Result<PluginInspectResult, PluginRefusal> {
        Err(PluginRefusal::new(
            PluginRefusalKind::UnreadablePath,
            "no such file",
        ))
    }

    async fn install(&self, install: PluginInstall) -> Result<(PluginId, PluginChange), PluginRefusal> {
        self.installs.lock().expect("installs").push(install);
        Ok((id(), PluginChange::Faulted))
    }

    async fn uninstall(&self, _id: &PluginId) -> Result<(), PluginRefusal> {
        Ok(())
    }

    async fn enable(&self, _id: &PluginId) -> Result<PluginChange, PluginRefusal> {
        Ok(PluginChange::Enabled)
    }

    async fn disable(&self, _id: &PluginId) -> Result<(), PluginRefusal> {
        Ok(())
    }

    async fn set_grant(&self, id: &PluginId, grant: Grant) -> Result<PluginChange, PluginRefusal> {
        let refusal = PluginRefusal::new(PluginRefusalKind::NotRequested, "not asked for");
        Err(refusal.of(id).about(grant.capability))
    }

    async fn list(&self) -> Result<Vec<PluginView>, PluginRefusal> {
        Ok(Vec::new())
    }

    async fn fault_counts_last_24_hours(&self) -> Result<Vec<(PluginId, u64)>, PluginRefusal> {
        Ok(Vec::new())
    }

    async fn logs(&self, _id: &PluginId) -> Result<PluginLogsResult, PluginRefusal> {
        Err(PluginRefusal::new(PluginRefusalKind::Store, "disk gone"))
    }
}

#[tokio::test(start_paused = true)]
async fn the_list_says_whether_packages_may_be_installed_from_a_file() {
    let mut peer = Peer::ready().await;

    let before = peer.ok("plugin.list", json!(null)).await;
    peer.ok("settings.patch", json!({ "plugins.allow_sideload": false }))
        .await;
    let after = peer.ok("plugin.list", json!(null)).await;

    assert_eq!(before, json!({ "plugins": [], "canSideload": true }));
    assert_eq!(after["canSideload"], false);
}

#[tokio::test(start_paused = true)]
async fn installing_passes_the_digest_and_the_setting_down_and_reports_each_change() {
    let plugins = Arc::new(Accepting::default());
    let mut peer = Peer::ready_with_plugins(plugins.clone()).await;
    peer.ok("events.subscribe", json!({ "kinds": ["plugin.changed"] }))
        .await;
    peer.ok("settings.patch", json!({ "plugins.allow_sideload": false }))
        .await;

    let installed = peer
        .ok(
            "plugin.install",
            json!({ "path": "/p/releases.bwx", "packageHash": "ab" }),
        )
        .await;

    assert_eq!(installed, json!({}));
    let install = plugins.installs.lock().expect("installs")[0].clone();
    assert_eq!(install.path, PathBuf::from("/p/releases.bwx"));
    assert_eq!(
        (install.package_hash.as_str(), install.can_sideload),
        ("ab", false)
    );
    let first = peer.notification_named("plugin.changed").await;
    let second = peer.notification_named("plugin.changed").await;
    assert_eq!(
        (&first["id"], &first["change"]),
        (&json!(ID), &json!("installed"))
    );
    assert_eq!(second["change"], "faulted", "its init failed");
    assert!(second["seq"].as_u64() > first["seq"].as_u64());
}

#[tokio::test(start_paused = true)]
async fn refusals_carry_their_kind_the_plugin_and_the_capability() {
    let mut peer = Peer::ready_with_plugins(Arc::new(Accepting::default())).await;

    let unreadable = peer
        .call("plugin.inspect", json!({ "path": "/nowhere.bwx" }))
        .await;
    let ungranted = peer
        .call("plugin.grant", json!({ "id": ID, "capability": "engine.jobs" }))
        .await;
    let broken = peer.call("plugin.logs", json!({ "id": ID })).await;

    let unreadable = unreadable.error.expect("refused");
    assert_eq!(unreadable.kind(), Some(ErrorKind::InvalidInput));
    assert_eq!(unreadable.data["path"], "path");
    let ungranted = ungranted.error.expect("refused");
    assert_eq!(
        (ungranted.code, ungranted.kind()),
        (1402, Some(ErrorKind::CapabilityDenied))
    );
    assert_eq!(ungranted.data["pluginId"], ID);
    assert_eq!(ungranted.data["capability"], "engine.jobs");
    assert_eq!(broken.error.expect("refused").kind(), Some(ErrorKind::Internal));
}

#[tokio::test(start_paused = true)]
async fn an_unknown_plugin_is_not_found_and_a_bad_id_is_bad_params() {
    let mut peer = Peer::ready_with_plugins(Arc::new(NoPlugins::default())).await;

    let unknown = peer.call("plugin.enable", json!({ "id": ID })).await;
    let malformed = peer.call("plugin.disable", json!({ "id": "../etc" })).await;
    let no_host = peer
        .call("plugin.install", json!({ "path": "/p.bwx", "packageHash": "ab" }))
        .await;

    let unknown = unknown.error.expect("refused");
    assert_eq!(unknown.kind(), Some(ErrorKind::NotFound));
    assert_eq!(unknown.data["pluginId"], ID);
    assert_eq!(
        malformed.error.expect("refused").kind(),
        Some(ErrorKind::InvalidParams)
    );
    assert_eq!(no_host.error.expect("refused").code, 1401);
}

#[tokio::test(start_paused = true)]
async fn turning_a_plugin_on_and_off_and_removing_it_are_reported() {
    let mut peer = Peer::ready_with_plugins(Arc::new(Accepting::default())).await;
    peer.ok("events.subscribe", json!({ "kinds": ["plugin.changed"] }))
        .await;

    peer.ok("plugin.disable", json!({ "id": ID })).await;
    peer.ok("plugin.enable", json!({ "id": ID })).await;
    peer.ok("plugin.uninstall", json!({ "id": ID, "keepCredentials": true }))
        .await;

    let mut changes = Vec::new();
    for _ in 0..3 {
        changes.push(peer.notification_named("plugin.changed").await["change"].clone());
    }
    assert_eq!(
        changes,
        [json!("disabled"), json!("enabled"), json!("uninstalled")]
    );
}
