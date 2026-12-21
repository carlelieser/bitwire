//! The settings in effect, changed with `settings.patch` and
//! `settings.reset` while the engine runs (ARCHITECTURE §12.4). A change is
//! stored per key as its JSON value, in the layer between `config.toml` and
//! the `BITWIRE_*` variables; it applies to transfers that start after it.

mod layers;
mod values;

use std::sync::{Arc, RwLock};

use bw_core::api::settings::SettingsPatch;
use bw_core::ports::{DomainEvent, StateWrite, StoragePort};
use serde_json::{Map, Value};
use tokio::sync::Mutex;

use crate::jobs::Jobs;
use crate::{AppError, Settings};
use layers::Resolved;
pub use layers::{ConfigFile, Layers};
pub(crate) use values::view;
use values::{KEYS, invalid, key, usable_folder};

pub(crate) struct LiveSettings {
    current: RwLock<Arc<Settings>>,
    layers: Resolved,
    /// The stored values by key; held for a whole change, so the stored
    /// values and the ones in effect match.
    stored: Mutex<Map<String, Value>>,
}

impl LiveSettings {
    /// `defaults` with `layers` and the stored values over them. Refuses a
    /// layer value this build does not accept; a stored value it does not
    /// accept is left out instead.
    pub async fn load(jobs: &Jobs, defaults: Settings, layers: Layers) -> Result<Self, AppError> {
        let layers = Resolved::new(defaults, layers)?;
        layers.effective(&Map::new())?;
        let mut stored = Map::new();
        for key in KEYS {
            let Some(text) = jobs.state.setting(key.name).await? else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let mut with_key = stored.clone();
            with_key.insert(key.name.to_owned(), value);
            if layers.effective(&with_key).is_ok() {
                stored = with_key;
            }
        }
        let settings = layers.effective(&stored)?;
        Ok(Self {
            current: RwLock::new(Arc::new(settings)),
            layers,
            stored: Mutex::new(stored),
        })
    }

    pub fn get(&self) -> Arc<Settings> {
        Arc::clone(&self.current.read().expect("settings lock"))
    }

    /// Checks every value, stores the changed keys, then puts them in
    /// effect. Refuses a key a variable or flag sets.
    pub async fn patch(
        &self,
        jobs: &Jobs,
        storage: &dyn StoragePort,
        patch: &SettingsPatch,
    ) -> Result<Arc<Settings>, AppError> {
        let mut stored = self.stored.lock().await;
        let changes = as_map(patch);
        for name in changes.keys() {
            self.layers.check_changeable(name)?;
        }
        let mut next_stored = stored.clone();
        next_stored.extend(changes.clone());
        let next = self.layers.effective(&next_stored)?;
        if patch.default_dir.is_some() {
            usable_folder(storage, &next.default_dir).await?;
        }
        self.apply(jobs, next, writes(changes)).await?;
        *stored = next_stored;
        Ok(self.get())
    }

    /// Forgets what was stored for `keys`, or every key, so the file's
    /// value or the default applies; a key a variable or flag sets keeps
    /// that value.
    pub async fn reset(&self, jobs: &Jobs, keys: Option<Vec<String>>) -> Result<Arc<Settings>, AppError> {
        let mut stored = self.stored.lock().await;
        let keys = keys.unwrap_or_else(|| KEYS.iter().map(|key| key.name.to_owned()).collect());
        let mut next_stored = stored.clone();
        for name in &keys {
            key(name).ok_or_else(|| invalid(name, "is not a setting"))?;
            next_stored.remove(name);
        }
        let next = self.layers.effective(&next_stored)?;
        let writes = keys.into_iter().map(StateWrite::DeleteSetting).collect();
        self.apply(jobs, next, writes).await?;
        *stored = next_stored;
        Ok(self.get())
    }

    async fn apply(&self, jobs: &Jobs, next: Settings, writes: Vec<StateWrite>) -> Result<(), AppError> {
        jobs.state.commit(writes).await?;
        *self.current.write().expect("settings lock") = Arc::new(next);
        jobs.events.publish(DomainEvent::SettingsChanged);
        Ok(())
    }
}

/// One write per key the patch sets.
fn writes(changes: Map<String, Value>) -> Vec<StateWrite> {
    changes
        .into_iter()
        .map(|(key, value)| StateWrite::PutSetting {
            key,
            value: value.to_string(),
        })
        .collect()
}

fn as_map(patch: &SettingsPatch) -> Map<String, Value> {
    match serde_json::to_value(patch).expect("settings serialize") {
        Value::Object(map) => map,
        _ => unreachable!("settings serialize to an object"),
    }
}
