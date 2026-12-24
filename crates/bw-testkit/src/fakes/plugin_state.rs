//! `PluginStatePort` in memory, beside [`MemoryState`]'s engine state.

use std::collections::BTreeMap;
use std::ops::Bound;

use async_trait::async_trait;
use bw_core::plugin::PluginId;
use bw_core::ports::{
    KvKey, KvListing, KvSet, KvWrite, PluginRecord, PluginStatePort, StateError, StateErrorKind, kv_row_bytes,
};
use bw_core::time::Timestamp;

use super::MemoryState;

/// Installed plugins, their packages, and their stores, each store with
/// its running total.
#[derive(Debug, Default)]
pub(super) struct Plugins {
    records: BTreeMap<PluginId, (PluginRecord, Vec<u8>)>,
    stores: BTreeMap<PluginId, BTreeMap<String, Entry>>,
    totals: BTreeMap<PluginId, u64>,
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

    fn bytes(&self, key: &str) -> u64 {
        kv_row_bytes(key.len(), self.value.len())
    }
}

fn missing(id: &PluginId) -> StateError {
    StateError::new(StateErrorKind::MissingParent, format!("no plugin {id}"))
}

impl Plugins {
    fn set(&mut self, write: KvWrite) -> Result<KvSet, StateError> {
        let (quota, now, row) = (write.quota(), write.now(), write.row_bytes());
        let entry = write.into_entry();
        if !self.records.contains_key(&entry.key.plugin) {
            return Err(missing(&entry.key.plugin));
        }
        let store = self.stores.entry(entry.key.plugin.clone()).or_default();
        let total = self.totals.entry(entry.key.plugin.clone()).or_default();
        let mut dropped = 0;
        store.retain(|key, stored| {
            let is_live = stored.is_live(now);
            if !is_live {
                dropped += stored.bytes(key);
            }
            is_live
        });
        *total -= dropped;
        let replaced = store
            .get(&entry.key.key)
            .map_or(0, |stored| stored.bytes(&entry.key.key));
        let written = (*total - replaced).saturating_add(row);
        if written > quota {
            return Ok(KvSet::QuotaExceeded);
        }
        let stored = Entry {
            value: entry.value,
            expires_at: entry.expires_at,
        };
        store.insert(entry.key.key, stored);
        *total = written;
        Ok(KvSet::Stored)
    }

    fn delete(&mut self, key: &KvKey) {
        let removed = self
            .stores
            .get_mut(&key.plugin)
            .and_then(|store| store.remove(&key.key));
        if let (Some(removed), Some(total)) = (removed, self.totals.get_mut(&key.plugin)) {
            *total -= removed.bytes(&key.key);
        }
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
        plugins.totals.remove(id);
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
        self.plugins.lock().expect("plugins lock").delete(key);
        Ok(())
    }

    async fn kv_keys(&self, listing: &KvListing, now: Timestamp) -> Result<Vec<String>, StateError> {
        let plugins = self.plugins.lock().expect("plugins lock");
        let Some(store) = plugins.stores.get(listing.plugin()) else {
            return Ok(Vec::new());
        };
        let (start, is_inclusive) = listing.start();
        let from = if is_inclusive {
            Bound::Included(start)
        } else {
            Bound::Excluded(start)
        };
        let live = store
            .range::<str, _>((from, Bound::Unbounded))
            .take_while(|(name, _)| name.starts_with(listing.prefix()))
            .filter(|(_, entry)| entry.is_live(now))
            .map(|(name, _)| Ok::<_, StateError>(name.clone()));
        listing.page(live)
    }

    async fn kv_bytes(&self, plugin: &PluginId) -> Result<u64, StateError> {
        let plugins = self.plugins.lock().expect("plugins lock");
        Ok(plugins.totals.get(plugin).copied().unwrap_or(0))
    }
}
