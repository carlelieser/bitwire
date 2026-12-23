//! `PluginStatePort` in memory, beside [`MemoryState`]'s engine state.

use std::collections::BTreeMap;

use async_trait::async_trait;
use bw_core::plugin::PluginId;
use bw_core::ports::{KvKey, KvSet, KvWrite, PluginRecord, PluginStatePort, StateError, StateErrorKind};
use bw_core::time::Timestamp;

use super::MemoryState;

/// Installed plugins, their packages, and their stores.
#[derive(Debug, Default)]
pub(super) struct Plugins {
    records: BTreeMap<PluginId, (PluginRecord, Vec<u8>)>,
    stores: BTreeMap<PluginId, BTreeMap<String, Entry>>,
}

#[derive(Clone, Debug)]
struct Entry {
    value: Vec<u8>,
    expires_at: Option<Timestamp>,
}

impl Entry {
    fn is_live(&self, now: Timestamp) -> bool {
        self.expires_at.is_none_or(|at| at > now)
    }
}

fn missing(id: &PluginId) -> StateError {
    StateError::new(StateErrorKind::MissingParent, format!("no plugin {id}"))
}

impl Plugins {
    fn set(&mut self, write: KvWrite) -> Result<KvSet, StateError> {
        if !self.records.contains_key(&write.key.plugin) {
            return Err(missing(&write.key.plugin));
        }
        let store = self.stores.entry(write.key.plugin.clone()).or_default();
        store.retain(|_, entry| entry.is_live(write.now));
        let others: usize = store
            .iter()
            .filter(|(key, _)| **key != write.key.key)
            .map(|(key, entry)| key.len() + entry.value.len())
            .sum();
        let total = others + write.key.key.len() + write.value.len();
        if u64::try_from(total).unwrap_or(u64::MAX) > write.quota {
            return Ok(KvSet::QuotaExceeded);
        }
        let entry = Entry {
            value: write.value,
            expires_at: write.expires_at,
        };
        store.insert(write.key.key, entry);
        Ok(KvSet::Stored)
    }
}

#[async_trait]
impl PluginStatePort for MemoryState {
    async fn plugins(&self) -> Result<Vec<PluginRecord>, StateError> {
        let plugins = self.plugins.lock().expect("plugins lock");
        Ok(plugins
            .records
            .values()
            .map(|(record, _)| record.clone())
            .collect())
    }

    async fn plugin(&self, id: &PluginId) -> Result<Option<PluginRecord>, StateError> {
        let plugins = self.plugins.lock().expect("plugins lock");
        Ok(plugins.records.get(id).map(|(record, _)| record.clone()))
    }

    async fn plugin_package(&self, id: &PluginId) -> Result<Option<Vec<u8>>, StateError> {
        let plugins = self.plugins.lock().expect("plugins lock");
        Ok(plugins.records.get(id).map(|(_, package)| package.clone()))
    }

    async fn put_plugin(&self, record: PluginRecord, package: Option<Vec<u8>>) -> Result<(), StateError> {
        let mut plugins = self.plugins.lock().expect("plugins lock");
        let kept = plugins
            .records
            .get(&record.id)
            .map(|(_, package)| package.clone());
        let package = package.or(kept).ok_or_else(|| missing(&record.id))?;
        plugins.records.insert(record.id.clone(), (record, package));
        Ok(())
    }

    async fn delete_plugin(&self, id: &PluginId) -> Result<bool, StateError> {
        let mut plugins = self.plugins.lock().expect("plugins lock");
        plugins.stores.remove(id);
        Ok(plugins.records.remove(id).is_some())
    }

    async fn kv_get(&self, key: &KvKey, now: Timestamp) -> Result<Option<Vec<u8>>, StateError> {
        let plugins = self.plugins.lock().expect("plugins lock");
        let entry = plugins
            .stores
            .get(&key.plugin)
            .and_then(|store| store.get(&key.key));
        Ok(entry
            .filter(|entry| entry.is_live(now))
            .map(|entry| entry.value.clone()))
    }

    async fn kv_set(&self, write: KvWrite) -> Result<KvSet, StateError> {
        self.plugins.lock().expect("plugins lock").set(write)
    }

    async fn kv_delete(&self, key: &KvKey) -> Result<(), StateError> {
        let mut plugins = self.plugins.lock().expect("plugins lock");
        if let Some(store) = plugins.stores.get_mut(&key.plugin) {
            store.remove(&key.key);
        }
        Ok(())
    }

    async fn kv_keys(&self, key: &KvKey, now: Timestamp) -> Result<Vec<String>, StateError> {
        let plugins = self.plugins.lock().expect("plugins lock");
        let Some(store) = plugins.stores.get(&key.plugin) else {
            return Ok(Vec::new());
        };
        let live = store
            .iter()
            .filter(|(name, entry)| name.starts_with(&key.key) && entry.is_live(now));
        Ok(live.map(|(name, _)| name.clone()).collect())
    }
}
