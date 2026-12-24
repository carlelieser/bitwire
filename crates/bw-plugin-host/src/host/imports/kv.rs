//! `bitwire:plugin/kv`: the plugin's own store, under `storage` (PLUGINS
//! §3.2, §4). Keys, values and listings are checked against their limits
//! before anything reaches the store; a listing is charged for each key at
//! what its row counts against the quota.

use bw_core::plugin::Capability;
use bw_core::ports::{KvEntry, KvKey, KvLimit, KvListing, KvSet, KvWrite, kv_row_bytes};
use bw_core::time::Timestamp;

use super::super::bindings::bitwire::plugin::kv::Host;
use super::super::bindings::bitwire::plugin::types::HostError;
use super::super::state::HostState;
use super::denied;

pub use bw_core::ports::{MAX_KV_KEY_BYTES as MAX_KEY_BYTES, MAX_KV_VALUE_BYTES as MAX_VALUE_BYTES};

type Answer<T> = wasmtime::Result<Result<T, HostError>>;

impl HostState {
    fn kv_key(&self, key: String) -> Result<KvKey, HostError> {
        self.broker.check(Capability::Storage).map_err(denied)?;
        if key.len() > MAX_KEY_BYTES {
            return Err(HostError::Invalid(KvLimit::KeyTooLong.to_string()));
        }
        Ok(KvKey {
            plugin: self.plugin.clone(),
            key,
        })
    }

    fn failed(error: &bw_core::ports::StateError) -> HostError {
        HostError::Failed(format!("the store failed: {}", error.message))
    }

    fn expiry(&self, ttl_seconds: Option<u32>) -> Option<Timestamp> {
        let now = self.ports.clock.wall();
        ttl_seconds.map(|seconds| Timestamp(now.0.saturating_add(i64::from(seconds))))
    }
}

impl Host for HostState {
    async fn get(&mut self, key: String) -> Answer<Option<Vec<u8>>> {
        let key = match self.kv_key(key) {
            Ok(key) => key,
            Err(error) => return Ok(Err(error)),
        };
        let read = self.ports.state.kv_get(&key, self.ports.clock.wall()).await;
        if let Ok(Some(value)) = &read {
            self.charge(value.len());
        }
        Ok(read.map_err(|error| Self::failed(&error)))
    }

    async fn set(&mut self, key: String, value: Vec<u8>, ttl_seconds: Option<u32>) -> Answer<()> {
        let key = match self.kv_key(key) {
            Ok(key) => key,
            Err(error) => return Ok(Err(error)),
        };
        self.charge(key.key.len().saturating_add(value.len()));
        let entry = KvEntry {
            key,
            value,
            expires_at: self.expiry(ttl_seconds),
        };
        let write = match KvWrite::new(entry, self.broker.kv_quota(), self.ports.clock.wall()) {
            Ok(write) => write,
            Err(limit) => return Ok(Err(HostError::Invalid(limit.to_string()))),
        };
        let stored = self.ports.state.kv_set(write).await;
        Ok(match stored {
            Ok(KvSet::Stored) => Ok(()),
            Ok(KvSet::QuotaExceeded) => Err(HostError::QuotaExceeded),
            Err(error) => Err(Self::failed(&error)),
        })
    }

    async fn delete(&mut self, key: String) -> Answer<()> {
        let key = match self.kv_key(key) {
            Ok(key) => key,
            Err(error) => return Ok(Err(error)),
        };
        let deleted = self.ports.state.kv_delete(&key).await;
        Ok(deleted.map_err(|error| Self::failed(&error)))
    }

    async fn list_keys(&mut self, prefix: String, after: Option<String>, limit: u32) -> Answer<Vec<String>> {
        let prefix = match self.kv_key(prefix) {
            Ok(prefix) => prefix,
            Err(error) => return Ok(Err(error)),
        };
        let listing = match KvListing::new(prefix, after, limit) {
            Ok(listing) => listing,
            Err(limit) => return Ok(Err(HostError::Invalid(limit.to_string()))),
        };
        let keys = self.ports.state.kv_keys(&listing, self.ports.clock.wall()).await;
        if let Ok(keys) = &keys {
            let rows = keys.iter().map(|key| kv_row_bytes(key.len(), 0));
            self.charge_fuel(rows.fold(0, u64::saturating_add));
        }
        Ok(keys.map_err(|error| Self::failed(&error)))
    }
}
