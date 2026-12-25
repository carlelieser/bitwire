use std::fmt;

use async_trait::async_trait;

use super::StateError;
use crate::plugin::{Capability, PluginId};
use crate::time::Timestamp;

/// Each call is atomic on its own.
#[async_trait]
pub trait PluginStatePort: Send + Sync {
    async fn plugins(&self) -> Result<Vec<PluginRecord>, StateError>;

    async fn plugin(&self, id: &PluginId) -> Result<Option<PluginRecord>, StateError>;

    async fn plugin_package(&self, id: &PluginId) -> Result<Option<Vec<u8>>, StateError>;

    /// With `None`, a stored plugin keeps its package.
    async fn put_plugin(&self, record: PluginRecord, package: Option<Vec<u8>>) -> Result<(), StateError>;

    async fn delete_plugin(&self, id: &PluginId) -> Result<bool, StateError>;

    async fn kv_get(&self, key: &KvKey, now: Timestamp) -> Result<Option<Vec<u8>>, StateError>;

    /// Expired rows go first. The total is kept with each write, so a write
    /// costs the same however many rows the plugin holds.
    async fn kv_set(&self, write: KvWrite) -> Result<KvSet, StateError>;

    async fn kv_delete(&self, key: &KvKey) -> Result<(), StateError>;

    /// Read by range, so a page costs the same however many keys lie outside it.
    async fn kv_keys(&self, listing: &KvListing, now: Timestamp) -> Result<Vec<String>, StateError>;

    /// An expired row counts until a write removes it.
    async fn kv_bytes(&self, plugin: &PluginId) -> Result<u64, StateError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisabledReason {
    User,
    /// Five faults in ten minutes.
    Faults,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginRecord {
    pub id: PluginId,
    pub version: String,
    pub manifest: String,
    pub digest: String,
    pub is_verified: bool,
    pub disabled: Option<DisabledReason>,
    /// Names only: each one's scope is what the stored `manifest` asks for,
    /// which the person approved.
    pub grants: Vec<Capability>,
    /// Never a secret: a `secret` field's value lives in the credential store.
    pub settings: String,
    pub installed_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KvKey {
    pub plugin: PluginId,
    pub key: String,
}

pub const MAX_KV_KEY_BYTES: usize = 256;
pub const MAX_KV_VALUE_BYTES: usize = 64 << 10;
/// So a store of empty values is bounded too.
pub const KV_ROW_OVERHEAD_BYTES: u64 = 64;

pub fn kv_row_bytes(key_bytes: usize, value_bytes: usize) -> u64 {
    let stored = u64::try_from(key_bytes.saturating_add(value_bytes)).unwrap_or(u64::MAX);
    stored.saturating_add(KV_ROW_OVERHEAD_BYTES)
}

pub const MAX_KV_LISTED_KEYS: u32 = 1_000;
pub const MAX_KV_LISTED_BYTES: usize = 64 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KvListing {
    prefix: KvKey,
    after: Option<String>,
    limit: u32,
}

impl KvListing {
    pub fn new(prefix: KvKey, after: Option<String>, limit: u32) -> Result<Self, KvLimit> {
        if prefix.key.len() > MAX_KV_KEY_BYTES {
            return Err(KvLimit::KeyTooLong);
        }
        if !(1..=MAX_KV_LISTED_KEYS).contains(&limit) {
            return Err(KvLimit::ListingLimit);
        }
        Ok(Self { prefix, after, limit })
    }

    pub fn plugin(&self) -> &PluginId {
        &self.prefix.plugin
    }

    pub fn prefix(&self) -> &str {
        &self.prefix.key
    }

    pub fn limit(&self) -> u32 {
        self.limit
    }

    pub fn start(&self) -> (&str, bool) {
        match self.after.as_deref() {
            Some(after) if after >= self.prefix() => (after, false),
            _ => (self.prefix(), true),
        }
    }

    /// The prefix with its last byte raised, which need not be UTF-8; none for
    /// the empty prefix.
    pub fn end(&self) -> Option<Vec<u8>> {
        let mut end = self.prefix.key.as_bytes().to_vec();
        while end.last() == Some(&u8::MAX) {
            end.pop();
        }
        let last = end.last_mut()?;
        *last += 1;
        Some(end)
    }

    pub fn page<E>(&self, keys: impl IntoIterator<Item = Result<String, E>>) -> Result<Vec<String>, E> {
        let mut page = Vec::new();
        let mut bytes = 0_usize;
        for key in keys.into_iter().take(self.limit as usize) {
            let key = key?;
            bytes = bytes.saturating_add(key.len());
            if bytes > MAX_KV_LISTED_BYTES {
                break;
            }
            page.push(key);
        }
        Ok(page)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KvEntry {
    pub key: KvKey,
    pub value: Vec<u8>,
    pub expires_at: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KvWrite {
    entry: KvEntry,
    quota: u64,
    now: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KvLimit {
    KeyTooLong,
    ValueTooLarge,
    ListingLimit,
}

impl fmt::Display for KvLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyTooLong => write!(formatter, "a key is at most {MAX_KV_KEY_BYTES} bytes"),
            Self::ValueTooLarge => write!(formatter, "a value is at most {MAX_KV_VALUE_BYTES} bytes"),
            Self::ListingLimit => write!(formatter, "a listing returns 1 to {MAX_KV_LISTED_KEYS} keys"),
        }
    }
}

impl std::error::Error for KvLimit {}

impl KvWrite {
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

    pub fn quota(&self) -> u64 {
        self.quota
    }

    pub fn now(&self) -> Timestamp {
        self.now
    }

    pub fn row_bytes(&self) -> u64 {
        kv_row_bytes(self.entry.key.key.len(), self.entry.value.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KvSet {
    Stored,
    QuotaExceeded,
}
