use std::fmt;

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

    /// Stores a value unless the plugin's live rows would then count more
    /// than the write's quota, each row its key, its value, and
    /// [`KV_ROW_OVERHEAD_BYTES`]. The plugin's rows expired by the write's
    /// `now` are removed first, whether or not the write is then stored.
    /// The plugin's total is kept with each write, so a write costs the
    /// same however many rows the plugin holds.
    async fn kv_set(&self, write: KvWrite) -> Result<KvSet, StateError>;

    async fn kv_delete(&self, key: &KvKey) -> Result<(), StateError>;

    /// The plugin's live keys that start with `prefix`, in byte order.
    async fn kv_keys(&self, key: &KvKey, now: Timestamp) -> Result<Vec<String>, StateError>;

    /// What the plugin's rows count against its quota, as kept with each
    /// write: every stored row, one that expired counted until a write
    /// removes it; 0 for a plugin with no rows.
    async fn kv_bytes(&self, plugin: &PluginId) -> Result<u64, StateError>;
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
    /// The capabilities the user granted, in their order: names only. What
    /// each one reaches (hosts, keys, programs, quota) is the scope the
    /// stored `manifest` asks for, which the person approved with it.
    pub grants: Vec<Capability>,
    /// The plugin's settings, a JSON object keyed by field id (PLUGINS
    /// §7.2). Never a secret: a `secret` field's value lives in the
    /// credential store, and this object holds no key for it.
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

/// The longest key a store holds, in bytes (PLUGINS §3.2).
pub const MAX_KV_KEY_BYTES: usize = 256;
/// The largest value a store holds, in bytes (PLUGINS §3.2).
pub const MAX_KV_VALUE_BYTES: usize = 64 << 10;
/// What each stored key counts against the quota besides its key and
/// value, so a store of empty values is bounded too (PLUGINS §3.2).
pub const KV_ROW_OVERHEAD_BYTES: u64 = 64;

/// What one row of a store counts against its quota.
pub fn kv_row_bytes(key_bytes: usize, value_bytes: usize) -> u64 {
    let stored = u64::try_from(key_bytes.saturating_add(value_bytes)).unwrap_or(u64::MAX);
    stored.saturating_add(KV_ROW_OVERHEAD_BYTES)
}

/// A value to store under a key, before its limits are checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KvEntry {
    pub key: KvKey,
    pub value: Vec<u8>,
    /// When the value expires; `None` keeps it until it is replaced or deleted.
    pub expires_at: Option<Timestamp>,
}

/// An entry within the key and value limits, with the quota it is held to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KvWrite {
    entry: KvEntry,
    quota: u64,
    now: Timestamp,
}

/// Why an entry cannot be written at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KvLimit {
    KeyTooLong,
    ValueTooLarge,
}

impl fmt::Display for KvLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyTooLong => write!(formatter, "a key is at most {MAX_KV_KEY_BYTES} bytes"),
            Self::ValueTooLarge => write!(formatter, "a value is at most {MAX_KV_VALUE_BYTES} bytes"),
        }
    }
}

impl std::error::Error for KvLimit {}

impl KvWrite {
    /// `entry`, held to `quota` bytes of the plugin's store at `now`.
    pub fn new(entry: KvEntry, quota: u64, now: Timestamp) -> Result<Self, KvLimit> {
        if entry.key.key.len() > MAX_KV_KEY_BYTES {
            return Err(KvLimit::KeyTooLong);
        }
        if entry.value.len() > MAX_KV_VALUE_BYTES {
            return Err(KvLimit::ValueTooLarge);
        }
        Ok(Self { entry, quota, now })
    }

    pub fn entry(&self) -> &KvEntry {
        &self.entry
    }

    pub fn into_entry(self) -> KvEntry {
        self.entry
    }

    /// The most bytes the plugin's store may count.
    pub fn quota(&self) -> u64 {
        self.quota
    }

    pub fn now(&self) -> Timestamp {
        self.now
    }

    /// What the row counts against the quota once written.
    pub fn row_bytes(&self) -> u64 {
        kv_row_bytes(self.entry.key.key.len(), self.entry.value.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KvSet {
    Stored,
    /// The store keeps what it had.
    QuotaExceeded,
}
