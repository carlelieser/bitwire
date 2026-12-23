//! Turning installed plugins on and off, regranting, and removing them
//! (PLUGINS §4, §8).

use crate::support::guest::{DATA, Guest, RESULT};
use crate::support::host::{NOW, id};
use crate::support::lifecycle::Plugins;
use bw_core::api::plugin::{CapabilityState, PluginStatus};
use bw_core::plugin::{Capability, PluginChange};
use bw_core::ports::{Grant, KvEntry, KvKey, KvWrite, PluginRefusalKind, PluginStatePort, PluginsPort};

const STORAGE: &str = "[capabilities]\nstorage = {}";

/// A plugin whose `shutdown` and `on-uninstall` each write `said` to the log.
fn saying(said: &str) -> Vec<u8> {
    let guest = Guest::new().data(DATA, said);
    let write = guest.import("bitwire:plugin/log", "write");
    let len = said.len();
    let say = format!("(call {write} (i32.const 2) (i32.const {DATA}) (i32.const {len}))");
    guest
        .body("lifecycle@1.0.0-rc.1|shutdown", &say)
        .body("lifecycle@1.0.0-rc.1|on-uninstall", &say)
        .build()
}

async fn status(plugins: &Plugins) -> PluginStatus {
    plugins.lifecycle.list().await.expect("listed")[0].status
}

fn messages(plugins: &Plugins) -> Vec<String> {
    plugins
        .logs
        .lines(&id())
        .into_iter()
        .map(|line| line.message)
        .collect()
}

#[tokio::test]
async fn disabling_shuts_it_down_and_enabling_starts_it_again() {
    let plugins = Plugins::new();
    plugins.install(&saying("bye"), "").await.expect("installed");

    plugins.lifecycle.disable(&id()).await.expect("disabled");
    let off = status(&plugins).await;
    let change = plugins.lifecycle.enable(&id()).await.expect("enabled");

    assert_eq!(off, PluginStatus::Disabled);
    assert_eq!(messages(&plugins), ["bye"]);
    assert_eq!(change, PluginChange::Enabled);
    assert_eq!(status(&plugins).await, PluginStatus::Enabled);
}

#[tokio::test]
async fn revoking_restarts_it_without_the_capability() {
    let plugins = Plugins::new();
    plugins
        .install(&saying("restarting"), STORAGE)
        .await
        .expect("installed");
    let revoke = Grant {
        capability: Capability::Storage,
        is_granted: false,
    };

    let change = plugins.lifecycle.set_grant(&id(), revoke).await.expect("revoked");

    assert_eq!(change, PluginChange::Updated);
    assert_eq!(
        messages(&plugins),
        ["restarting"],
        "the old instance was shut down"
    );
    let listed = plugins.lifecycle.list().await.expect("listed");
    assert_eq!(listed[0].capabilities[0].state, CapabilityState::Revoked);
    assert_eq!(listed[0].status, PluginStatus::Enabled);
}

#[tokio::test]
async fn a_capability_the_manifest_does_not_ask_for_cannot_be_granted() {
    let plugins = Plugins::new();
    plugins
        .install(&Guest::new().build(), STORAGE)
        .await
        .expect("installed");
    let grant = Grant {
        capability: Capability::Exec,
        is_granted: true,
    };

    let refusal = plugins
        .lifecycle
        .set_grant(&id(), grant)
        .await
        .expect_err("not requested");

    assert_eq!(refusal.kind, PluginRefusalKind::NotRequested);
    assert_eq!(
        (refusal.plugin, refusal.capability),
        (Some(id()), Some(Capability::Exec))
    );
    let record = plugins.state.plugin(&id()).await.expect("store").expect("stored");
    assert_eq!(record.grants, [Capability::Storage]);
}

#[tokio::test]
async fn uninstalling_forgets_the_plugin_its_data_and_its_log() {
    let plugins = Plugins::new();
    plugins
        .install(&saying("cleaning up"), STORAGE)
        .await
        .expect("installed");
    let key = KvKey {
        plugin: id(),
        key: "k".to_owned(),
    };
    let entry = KvEntry {
        key: key.clone(),
        value: b"v".to_vec(),
        expires_at: None,
    };
    let write = KvWrite::new(entry, 1024, NOW).expect("within the limits");
    plugins.state.kv_set(write).await.expect("kv set");

    plugins.lifecycle.uninstall(&id()).await.expect("uninstalled");

    assert!(
        messages(&plugins).is_empty(),
        "what on-uninstall wrote went with the log"
    );
    assert!(plugins.state.plugin(&id()).await.expect("store").is_none());
    assert_eq!(plugins.state.kv_get(&key, NOW).await.expect("kv get"), None);
    let again = plugins.lifecycle.uninstall(&id()).await.expect_err("gone");
    assert_eq!(again.kind, PluginRefusalKind::UnknownPlugin);
}

#[tokio::test]
async fn a_restarted_engine_starts_the_plugins_that_were_on() {
    let plugins = Plugins::new();
    plugins
        .install(&Guest::new().build(), "")
        .await
        .expect("installed");

    let restarted = Plugins::over(plugins.state.clone());
    let before = status(&restarted).await;
    let started = restarted.lifecycle.resume().await.expect("resumed");

    assert_eq!(
        before,
        PluginStatus::Faulted,
        "on but not running is not shown as on"
    );
    assert_eq!(started, [id()]);
    assert_eq!(status(&restarted).await, PluginStatus::Enabled);
}

#[tokio::test]
async fn logs_count_the_calls_and_the_memory_they_held() {
    let plugins = Plugins::new();
    let grow = format!("(drop (memory.grow (i32.const 3)))\n i32.const {RESULT}");
    let guest = Guest::new().body("lifecycle@1.0.0-rc.1|init", &grow);
    plugins.install(&guest.build(), "").await.expect("installed");

    let logs = plugins.lifecycle.logs(&id()).await.expect("logs");

    assert_eq!((logs.calls, logs.faults), (2, 0), "instantiating and init");
    assert_eq!(logs.peak_memory_bytes, 4 * 65_536);
}

#[tokio::test]
async fn a_plugin_nobody_installed_is_unknown() {
    let plugins = Plugins::new();

    let refusals = [
        plugins.lifecycle.enable(&id()).await.expect_err("enable"),
        plugins.lifecycle.logs(&id()).await.expect_err("logs"),
    ];

    assert!(
        refusals
            .iter()
            .all(|refusal| refusal.kind == PluginRefusalKind::UnknownPlugin)
    );
}

/// `on-uninstall` never returns, so the store is looked at while the
/// engine waits out its 10 s: the plugin and its data are still there.
#[tokio::test]
async fn on_uninstall_runs_before_the_plugin_and_its_data_go() {
    const ON_UNINSTALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
    let plugins = Plugins::new();
    let guest = Guest::new().body("lifecycle@1.0.0-rc.1|on-uninstall", "(loop (br 0))");
    plugins.install(&guest.build(), "").await.expect("installed");

    let plugin = id();
    let mut uninstall = std::pin::pin!(plugins.lifecycle.uninstall(&plugin));
    let during = tokio::select! {
        biased;
        _ = &mut uninstall => panic!("uninstalled before on-uninstall timed out"),
        stored = async {
            plugins
                .clock
                .sleeping(|sleeper| sleeper.due - sleeper.started == ON_UNINSTALL_TIMEOUT)
                .await;
            plugins.state.plugin(&plugin).await.expect("store")
        } => stored,
    };
    plugins.clock.advance(ON_UNINSTALL_TIMEOUT);
    uninstall.await.expect("uninstalled");

    assert!(during.is_some(), "still stored while on-uninstall ran");
    assert!(plugins.state.plugin(&plugin).await.expect("store").is_none());
}

#[tokio::test]
async fn a_capability_this_engine_does_not_provide_cannot_be_granted() {
    let plugins = Plugins::new();
    let tail = "[capabilities]\nnotify = { optional = true }";
    plugins
        .install(&Guest::new().build(), tail)
        .await
        .expect("installed");
    let grant = Grant {
        capability: Capability::Notify,
        is_granted: true,
    };

    let refusal = plugins
        .lifecycle
        .set_grant(&id(), grant)
        .await
        .expect_err("refused");

    assert_eq!(refusal.kind, PluginRefusalKind::UnsupportedCapability);
    assert_eq!(refusal.capability, Some(Capability::Notify));
    let record = plugins.state.plugin(&id()).await.expect("store").expect("stored");
    assert_eq!(record.grants, Vec::new());
}
