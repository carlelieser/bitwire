//! `bitwire:plugin/kv`: the plugin's own store, under `storage` (PLUGINS
//! §3.2, §4). Keys and values are checked against their limits before
//! anything reaches the store.

use bw_core::plugin::Capability;
use bw_core::ports::{KvKey, KvSet, KvWrite};
use bw_core::time::Timestamp;

use super::super::bindings::bitwire::plugin::kv::Host;
use super::super::bindings::bitwire::plugin::types::HostError;
use super::super::state::HostState;
use super::denied;

/// The longest key, in bytes.
pub const MAX_KEY_BYTES: usize = 256;
/// The largest value, in bytes.
pub const MAX_VALUE_BYTES: usize = 64 * 1024;

type Answer<T> = wasmtime::Result<Result<T, HostError>>;

impl HostState {
    fn kv_key(&self, key: String) -> Result<KvKey, HostError> {
        self.broker.check(Capability::Storage).map_err(denied)?;
        if key.len() > MAX_KEY_BYTES {
            return Err(HostError::Invalid(format!(
                "a key is at most {MAX_KEY_BYTES} bytes"
            )));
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
        Ok(read.map_err(|error| Self::failed(&error)))
    }

    async fn set(&mut self, key: String, value: Vec<u8>, ttl_seconds: Option<u32>) -> Answer<()> {
        let key = match self.kv_key(key) {
            Ok(key) => key,
            Err(error) => return Ok(Err(error)),
        };
        if value.len() > MAX_VALUE_BYTES {
            return Ok(Err(HostError::Invalid(format!(
                "a value is at most {MAX_VALUE_BYTES} bytes"
            ))));
        }
        let write = KvWrite {
            key,
            value,
            expires_at: self.expiry(ttl_seconds),
            quota: self.broker.kv_quota(),
            now: self.ports.clock.wall(),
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

    async fn list_keys(&mut self, prefix: String) -> Answer<Vec<String>> {
        let prefix = match self.kv_key(prefix) {
            Ok(prefix) => prefix,
            Err(error) => return Ok(Err(error)),
        };
        let keys = self.ports.state.kv_keys(&prefix, self.ports.clock.wall()).await;
        Ok(keys.map_err(|error| Self::failed(&error)))
    }
}
