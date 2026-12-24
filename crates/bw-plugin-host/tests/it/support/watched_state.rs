//! A plugin store over the testkit's memory store that a test can stop
//! or damage: every `kv_get` held at a gate until the test opens it, one
//! plugin's package held until the test lets it be read, or every
//! package lost, as a damaged database would. It counts the packages it
//! is asked for, and can hide a stored plugin from one lookup, as if that
//! lookup ran before the plugin was stored.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::plugin::PluginId;
use bw_core::ports::{KvKey, KvListing, KvSet, KvWrite, PluginRecord, PluginStatePort, StateError};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;
use tokio::sync::{Notify, Semaphore};

/// What the store stops or loses.
#[derive(Clone, Debug, Default)]
pub enum Hold {
    /// Nothing: every call goes straight through.
    #[default]
    Nothing,
    /// Every `kv_get` waits at the gate.
    KvReads,
    /// The reading of this plugin's package waits.
    Package(PluginId),
    /// No package is found.
    LostPackages,
}

pub struct WatchedState {
    pub inner: Arc<MemoryState>,
    hold: Hold,
    reached: Notify,
    open: Semaphore,
    reads: Mutex<BTreeMap<PluginId, usize>>,
    hidden: Mutex<Option<PluginId>>,
}

impl WatchedState {
    pub fn new(inner: Arc<MemoryState>, hold: Hold) -> Self {
        Self {
            inner,
            hold,
            reached: Notify::new(),
            open: Semaphore::new(0),
            reads: Mutex::default(),
            hidden: Mutex::default(),
        }
    }

    /// Waits until a call is held.
    pub async fn reached(&self) {
        self.reached.notified().await;
    }

    /// Lets one held call through.
    pub fn open(&self) {
        self.open.add_permits(1);
    }

    /// How often `id`'s package has been asked for.
    pub fn reads(&self, id: &PluginId) -> usize {
        self.reads.lock().expect("reads").get(id).copied().unwrap_or(0)
    }

    /// The next lookup of `id` finds nothing.
    pub fn hide_once(&self, id: PluginId) {
        *self.hidden.lock().expect("hidden") = Some(id);
    }

    async fn wait_at_gate(&self) {
        self.reached.notify_one();
        let _permit = self.open.acquire().await.expect("the gate stays");
    }
}

#[async_trait]
impl PluginStatePort for WatchedState {
    async fn plugins(&self) -> Result<Vec<PluginRecord>, StateError> {
        self.inner.plugins().await
    }

    async fn plugin(&self, id: &PluginId) -> Result<Option<PluginRecord>, StateError> {
        let found_hidden = self.hidden.lock().expect("hidden").take_if(|hidden| hidden == id);
        if found_hidden.is_some() {
            return Ok(None);
        }
        self.inner.plugin(id).await
    }

    async fn plugin_package(&self, id: &PluginId) -> Result<Option<Vec<u8>>, StateError> {
        *self.reads.lock().expect("reads").entry(id.clone()).or_default() += 1;
        match &self.hold {
            Hold::LostPackages => return Ok(None),
            Hold::Package(held) if held == id => self.wait_at_gate().await,
            _ => {}
        }
        self.inner.plugin_package(id).await
    }

    async fn put_plugin(&self, record: PluginRecord, package: Option<Vec<u8>>) -> Result<(), StateError> {
        self.inner.put_plugin(record, package).await
    }

    async fn delete_plugin(&self, id: &PluginId) -> Result<bool, StateError> {
        self.inner.delete_plugin(id).await
    }

    async fn kv_get(&self, key: &KvKey, now: Timestamp) -> Result<Option<Vec<u8>>, StateError> {
        if matches!(self.hold, Hold::KvReads) {
            self.wait_at_gate().await;
        }
        self.inner.kv_get(key, now).await
    }

    async fn kv_set(&self, write: KvWrite) -> Result<KvSet, StateError> {
        self.inner.kv_set(write).await
    }

    async fn kv_delete(&self, key: &KvKey) -> Result<(), StateError> {
        self.inner.kv_delete(key).await
    }

    async fn kv_keys(&self, listing: &KvListing, now: Timestamp) -> Result<Vec<String>, StateError> {
        self.inner.kv_keys(listing, now).await
    }

    async fn kv_bytes(&self, plugin: &PluginId) -> Result<u64, StateError> {
        self.inner.kv_bytes(plugin).await
    }
}
