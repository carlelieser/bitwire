//! A plugin store whose `kv_get` waits for the test: a call reading its
//! store stops there, in flight, until the test opens the gate.

use std::sync::Arc;

use async_trait::async_trait;
use bw_core::plugin::PluginId;
use bw_core::ports::{KvKey, KvListing, KvSet, KvWrite, PluginRecord, PluginStatePort, StateError};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;
use tokio::sync::{Notify, Semaphore};

pub struct Gate {
    pub inner: Arc<MemoryState>,
    reached: Notify,
    open: Semaphore,
}

impl Gate {
    pub fn new(inner: Arc<MemoryState>) -> Self {
        Self {
            inner,
            reached: Notify::new(),
            open: Semaphore::new(0),
        }
    }

    /// Waits until a `kv_get` is held at the gate.
    pub async fn reached(&self) {
        self.reached.notified().await;
    }

    /// Lets the held `kv_get` through.
    pub fn open(&self) {
        self.open.add_permits(1);
    }
}

#[async_trait]
impl PluginStatePort for Gate {
    async fn plugins(&self) -> Result<Vec<PluginRecord>, StateError> {
        self.inner.plugins().await
    }

    async fn plugin(&self, id: &PluginId) -> Result<Option<PluginRecord>, StateError> {
        self.inner.plugin(id).await
    }

    async fn plugin_package(&self, id: &PluginId) -> Result<Option<Vec<u8>>, StateError> {
        self.inner.plugin_package(id).await
    }

    async fn put_plugin(&self, record: PluginRecord, package: Option<Vec<u8>>) -> Result<(), StateError> {
        self.inner.put_plugin(record, package).await
    }

    async fn delete_plugin(&self, id: &PluginId) -> Result<bool, StateError> {
        self.inner.delete_plugin(id).await
    }

    async fn kv_get(&self, key: &KvKey, now: Timestamp) -> Result<Option<Vec<u8>>, StateError> {
        self.reached.notify_one();
        let _permit = self.open.acquire().await.expect("the gate stays");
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
