//! `PluginStatePort` on the same database as the engine's state.

use async_trait::async_trait;
use bw_core::plugin::PluginId;
use bw_core::ports::{KvKey, KvSet, KvWrite, PluginRecord, PluginStatePort, StateError, StateErrorKind};
use bw_core::time::Timestamp;

use crate::{SqliteStore, plugin_kv, plugins};

#[async_trait]
impl PluginStatePort for SqliteStore {
    async fn plugins(&self) -> Result<Vec<PluginRecord>, StateError> {
        self.run(plugins::all).await
    }

    async fn plugin(&self, id: &PluginId) -> Result<Option<PluginRecord>, StateError> {
        let id = id.clone();
        self.run(move |connection| plugins::one(connection, &id)).await
    }

    async fn plugin_package(&self, id: &PluginId) -> Result<Option<Vec<u8>>, StateError> {
        let id = id.clone();
        self.run(move |connection| plugins::package(connection, &id))
            .await
    }

    async fn put_plugin(&self, record: PluginRecord, package: Option<Vec<u8>>) -> Result<(), StateError> {
        let id = record.id.clone();
        let is_written = self
            .run(move |connection| plugins::put(connection, &record, package.as_deref()))
            .await?;
        if is_written {
            return Ok(());
        }
        let message = format!("no plugin {id} to update; a new plugin needs its package");
        Err(StateError::new(StateErrorKind::MissingParent, message))
    }

    async fn delete_plugin(&self, id: &PluginId) -> Result<bool, StateError> {
        let id = id.clone();
        self.run(move |connection| plugins::delete(connection, &id)).await
    }

    async fn kv_get(&self, key: &KvKey, now: Timestamp) -> Result<Option<Vec<u8>>, StateError> {
        let key = key.clone();
        self.run(move |connection| plugin_kv::get(connection, &key, now))
            .await
    }

    async fn kv_set(&self, write: KvWrite) -> Result<KvSet, StateError> {
        self.run(move |connection| plugin_kv::set(connection, &write))
            .await
    }

    async fn kv_delete(&self, key: &KvKey) -> Result<(), StateError> {
        let key = key.clone();
        self.run(move |connection| plugin_kv::delete(connection, &key))
            .await
    }

    async fn kv_keys(&self, key: &KvKey, now: Timestamp) -> Result<Vec<String>, StateError> {
        let key = key.clone();
        self.run(move |connection| plugin_kv::keys(connection, &key, now))
            .await
    }
}
