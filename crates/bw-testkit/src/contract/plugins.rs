//! `PluginStatePort`: plugins read back exactly, a package stays with its
//! plugin until replaced, removing a plugin takes its store along, and
//! each store keeps its keys apart, honours expiry, and holds its quota
//! with a running total.

use bw_core::plugin::{Capability, PluginId};
use bw_core::ports::{
    DisabledReason, KvEntry, KvKey, KvListing, KvSet, KvWrite, MAX_KV_LISTED_KEYS, PluginRecord,
    PluginStatePort, StateErrorKind,
};
use bw_core::time::Timestamp;

pub(super) const NOW: Timestamp = Timestamp(1_700_000_000);

/// Runs the suite; `state` must hold no plugins.
pub async fn run(state: &dyn PluginStatePort) {
    records_read_back_exactly(state).await;
    a_package_stays_until_replaced(state).await;
    super::plugin_kv::run(state).await;
    super::plugin_kv_totals::run(state).await;
    super::plugin_kv_listing::run(state).await;
    removing_a_plugin_removes_its_store(state).await;
}

pub(super) fn id(text: &str) -> PluginId {
    text.parse().expect("contract plugin id")
}

pub(super) fn record(text: &str) -> PluginRecord {
    PluginRecord {
        id: id(text),
        version: "1.2.0".to_owned(),
        manifest: "[plugin]\nid = \"x\"\n".to_owned(),
        digest: "ab".repeat(32),
        is_verified: false,
        disabled: None,
        grants: Vec::new(),
        settings: "{}".to_owned(),
        installed_at: NOW,
        updated_at: NOW,
    }
}

pub(super) fn key(plugin: &str, key: &str) -> KvKey {
    KvKey {
        plugin: id(plugin),
        key: key.to_owned(),
    }
}

pub(super) fn entry(plugin: &str, name: &str, value: &[u8]) -> KvEntry {
    KvEntry {
        key: key(plugin, name),
        value: value.to_vec(),
        expires_at: None,
    }
}

/// `entry` held to `quota` at `now`.
pub(super) fn held(entry: KvEntry, quota: u64, now: Timestamp) -> KvWrite {
    KvWrite::new(entry, quota, now).expect("within the key and value limits")
}

/// The plugin's live keys at `now` that start with `prefix`, all of them
/// in one page.
pub(super) async fn listed(
    state: &dyn PluginStatePort,
    plugin: &str,
    prefix: &str,
    now: Timestamp,
) -> Vec<String> {
    let listing = KvListing::new(key(plugin, prefix), None, MAX_KV_LISTED_KEYS).expect("a listing");
    state.kv_keys(&listing, now).await.expect("keys")
}

pub(super) fn write(plugin: &str, name: &str, value: &[u8]) -> KvWrite {
    held(entry(plugin, name, value), 1 << 20, NOW)
}

pub(super) async fn put(state: &dyn PluginStatePort, record: PluginRecord, package: Option<&[u8]>) {
    state
        .put_plugin(record, package.map(<[u8]>::to_vec))
        .await
        .unwrap_or_else(|error| panic!("put plugin failed: {error}"));
}

async fn records_read_back_exactly(state: &dyn PluginStatePort) {
    let mut second = record("dev.contract.b");
    second.disabled = Some(DisabledReason::Faults);
    second.grants = vec![Capability::Storage, Capability::Network];
    second.settings = r#"{"server":"https://example.com"}"#.to_owned();
    second.is_verified = true;
    put(state, second.clone(), Some(b"package b")).await;
    put(state, record("dev.contract.a"), Some(b"package a")).await;
    let listed = state.plugins().await.expect("plugins");
    assert_eq!(
        listed,
        vec![record("dev.contract.a"), second.clone()],
        "plugins are listed by id"
    );
    let read = state.plugin(&second.id).await.expect("plugin");
    assert_eq!(read, Some(second), "a plugin reads back exactly");
    assert_eq!(
        state.plugin(&id("dev.contract.none")).await.expect("plugin"),
        None
    );
    for name in ["dev.contract.a", "dev.contract.b"] {
        assert!(
            state.delete_plugin(&id(name)).await.expect("delete"),
            "{name} was there"
        );
    }
    assert!(
        !state.delete_plugin(&id("dev.contract.a")).await.expect("delete"),
        "removed once"
    );
}

async fn a_package_stays_until_replaced(state: &dyn PluginStatePort) {
    let plugin = id("dev.contract.package");
    let refused = state.put_plugin(record("dev.contract.package"), None).await;
    assert_eq!(
        refused.map_err(|error| error.kind),
        Err(StateErrorKind::MissingParent),
        "a new plugin needs its package"
    );
    assert_eq!(
        state.plugin(&plugin).await.expect("plugin"),
        None,
        "a refused put stores nothing"
    );
    put(state, record("dev.contract.package"), Some(b"first")).await;
    let mut disabled = record("dev.contract.package");
    disabled.disabled = Some(DisabledReason::User);
    put(state, disabled.clone(), None).await;
    assert_eq!(state.plugin(&plugin).await.expect("plugin"), Some(disabled));
    assert_eq!(
        state.plugin_package(&plugin).await.expect("package").as_deref(),
        Some(&b"first"[..])
    );
    put(state, record("dev.contract.package"), Some(b"second")).await;
    assert_eq!(
        state.plugin_package(&plugin).await.expect("package").as_deref(),
        Some(&b"second"[..])
    );
    state.delete_plugin(&plugin).await.expect("delete");
    assert_eq!(
        state.plugin_package(&plugin).await.expect("package"),
        None,
        "the package goes with it"
    );
}

async fn removing_a_plugin_removes_its_store(state: &dyn PluginStatePort) {
    put(state, record("dev.contract.gone"), Some(b"p")).await;
    put(state, record("dev.contract.stays"), Some(b"p")).await;
    let other = state.kv_set(write("dev.contract.stays", "k", b"w")).await;
    assert_eq!(other.expect("set"), KvSet::Stored);
    let stored = state.kv_set(write("dev.contract.gone", "k", b"v")).await;
    assert_eq!(stored.expect("set"), KvSet::Stored);
    put(state, record("dev.contract.gone"), Some(b"update")).await;
    let kept = value_of(state, "dev.contract.gone").await;
    assert_eq!(kept.as_deref(), Some(&b"v"[..]), "an update keeps the store");
    remove(state, "dev.contract.gone").await;
    put(state, record("dev.contract.gone"), Some(b"p")).await;
    let gone = value_of(state, "dev.contract.gone").await;
    assert_eq!(gone, None, "a reinstalled plugin starts with an empty store");
    let kept = value_of(state, "dev.contract.stays").await;
    assert_eq!(kept.as_deref(), Some(&b"w"[..]), "another plugin's store stays");
    remove(state, "dev.contract.stays").await;
    remove(state, "dev.contract.gone").await;
}

async fn value_of(state: &dyn PluginStatePort, plugin: &str) -> Option<Vec<u8>> {
    state.kv_get(&key(plugin, "k"), NOW).await.expect("get")
}

async fn remove(state: &dyn PluginStatePort, plugin: &str) {
    state.delete_plugin(&id(plugin)).await.expect("delete");
}
