//! A plugin store that holds the reading of one plugin's package until the
//! test lets it through, and counts every package it reads, so a test can
//! stop a start while it loads and see what else loads meanwhile.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::plugin::PluginId;
use bw_core::ports::{KvKey, KvListing, KvSet, KvWrite, PluginRecord, PluginStatePort, StateError};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;
use tokio::sync::Semaphore;

pub struct HeldPackage {
    pub inner: Arc<MemoryState>,
    held: PluginId,
    open: Semaphore,
    reads: Mutex<BTreeMap<PluginId, usize>>,
}

impl HeldPackage {
    pub fn new(inner: Arc<MemoryState>, held: PluginId) -> Self {
        Self {
            inner,
            held,
            open: Semaphore::new(0),
            reads: Mutex::default(),
        }
    }

    /// Lets the held package be read.
    pub fn open(&self) {
        self.open.add_permits(1);
    }

    /// How often `id`'s package has been asked for.
    pub fn reads(&self, id: &PluginId) -> usize {
        self.reads.lock().expect("reads").get(id).copied().unwrap_or(0)
    }
}

#[async_trait]
impl PluginStatePort for HeldPackage {
    async fn plugins(&self) -> Result<Vec<PluginRecord>, StateError> {
        self.inner.plugins().await
    }

    async fn plugin(&self, id: &PluginId) -> Result<Option<PluginRecord>, StateError> {
        self.inner.plugin(id).await
    }

    async fn plugin_package(&self, id: &PluginId) -> Result<Option<Vec<u8>>, StateError> {
        *self.reads.lock().expect("reads").entry(id.clone()).or_default() += 1;
        if *id == self.held {
            let _permit = self.open.acquire().await.expect("the gate stays");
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
