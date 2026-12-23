use async_trait::async_trait;

use super::StateError;
use crate::plugin::{Capability, PluginId};
use crate::time::Timestamp;

/// Installed plugins and their key-value stores, the `plugins` and
/// `plugin_kv` tables (ARCHITECTURE §8.1). Each call is atomic on its own.
#[async_trait]
pub trait PluginStatePort: Send + Sync {
    /// Every installed plugin, by id; packages are not loaded.
    async fn plugins(&self) -> Result<Vec<PluginRecord>, StateError>;

    async fn plugin(&self, id: &PluginId) -> Result<Option<PluginRecord>, StateError>;

    /// The `.bwx` bytes the plugin was installed from.
    async fn plugin_package(&self, id: &PluginId) -> Result<Option<Vec<u8>>, StateError>;

    /// Inserts or replaces a plugin. A new plugin needs its package; with
    /// `None`, a plugin already stored keeps the package it has.
    async fn put_plugin(&self, record: PluginRecord, package: Option<Vec<u8>>) -> Result<(), StateError>;

    /// Removes a plugin with its package and its key-value store; false
    /// when there was none.
    async fn delete_plugin(&self, id: &PluginId) -> Result<bool, StateError>;

    /// The value under `key`, unless it expired by `now`.
    async fn kv_get(&self, key: &KvKey, now: Timestamp) -> Result<Option<Vec<u8>>, StateError>;

    /// Stores a value unless the plugin's live keys and values would then
    /// hold more than `quota` bytes; expired keys count for nothing.
    async fn kv_set(&self, write: KvWrite) -> Result<KvSet, StateError>;

    async fn kv_delete(&self, key: &KvKey) -> Result<(), StateError>;

    /// The plugin's live keys that start with `prefix`, in byte order.
    async fn kv_keys(&self, key: &KvKey, now: Timestamp) -> Result<Vec<String>, StateError>;
}

/// Why a plugin is not running.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisabledReason {
    /// `plugin.disable`.
    User,
    /// Five faults in ten minutes (PLUGINS §5).
    Faults,
    /// Compiling, instantiating, or `lifecycle.init` failed (PLUGINS §8).
    Failed,
}

impl DisabledReason {
    pub const ALL: [Self; 3] = [Self::User, Self::Faults, Self::Failed];

    pub fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Faults => "faults",
            Self::Failed => "failed",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.name() == name)
    }
}

/// An installed plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginRecord {
    pub id: PluginId,
    pub version: String,
    /// The package's `bitwire-plugin.toml`, as installed.
    pub manifest: String,
    /// The package digest, lowercase hex (PLUGINS §3).
    pub digest: String,
    /// Whether the package's signature was verified; a sideloaded package
    /// is unverified (PLUGINS §9.2).
    pub is_verified: bool,
    /// `None` while enabled.
    pub disabled: Option<DisabledReason>,
    /// The capabilities the user granted, in their order.
    pub grants: Vec<Capability>,
    /// The plugin's settings, a JSON object keyed by field id (PLUGINS §7.2).
    pub settings: String,
    pub installed_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A key in one plugin's store; for [`PluginStatePort::kv_keys`], the prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KvKey {
    pub plugin: PluginId,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KvWrite {
    pub key: KvKey,
    pub value: Vec<u8>,
    /// When the value expires; `None` keeps it until it is replaced or deleted.
    pub expires_at: Option<Timestamp>,
    /// The most bytes of keys and values the plugin's store may hold.
    pub quota: u64,
    pub now: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KvSet {
    Stored,
    /// The store keeps what it had.
    QuotaExceeded,
}
