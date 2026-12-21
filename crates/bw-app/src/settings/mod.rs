//! The settings in effect, changed with `settings.patch` and
//! `settings.reset` while the engine
//! runs (ARCHITECTURE §12.4). Each key is stored as its JSON value; a
//! change applies to transfers that start after it.

mod values;

use std::sync::{Arc, RwLock};

use bw_core::api::settings::SettingsPatch;
use bw_core::ports::{DomainEvent, StateWrite, StoragePort};
use serde_json::{Map, Value};
use tokio::sync::Mutex;

use crate::jobs::Jobs;
use crate::{AppError, Settings};
pub(crate) use values::view;
use values::{check_retry, invalid, patched, restore, usable_folder};

pub(crate) struct LiveSettings {
    current: RwLock<Arc<Settings>>,
    /// What the engine was started with, which a reset goes back to.
    defaults: Settings,
    /// One patch at a time, so a stored change and the one in effect match.
    patching: Mutex<()>,
}

impl LiveSettings {
    /// `settings` with the stored values over it; a stored value this build
    /// refuses keeps the value from `settings`.
    pub async fn load(jobs: &Jobs, defaults: Settings) -> Result<Self, AppError> {
        let mut settings = defaults.clone();
        for key in keys(&settings) {
            let Some(text) = jobs.state.setting(&key).await? else {
                continue;
            };
            let stored = single(&key, &text).and_then(|patch| patched(&settings, &patch));
            if let Ok(with_stored) = stored {
                settings = with_stored;
            }
        }
        Ok(Self {
            current: RwLock::new(Arc::new(settings)),
            defaults,
            patching: Mutex::new(()),
        })
    }

    pub fn get(&self) -> Arc<Settings> {
        Arc::clone(&self.current.read().expect("settings lock"))
    }

    /// Checks every value, stores the changed keys, then puts them in effect.
    pub async fn patch(
        &self,
        jobs: &Jobs,
        storage: &dyn StoragePort,
        patch: &SettingsPatch,
    ) -> Result<Arc<Settings>, AppError> {
        let _patching = self.patching.lock().await;
        let next = patched(&self.get(), patch)?;
        if patch.default_dir.is_some() {
            usable_folder(storage, &next.default_dir).await?;
        }
        self.apply(jobs, next, writes(patch)).await
    }

    /// Puts `keys`, or every key, back to the defaults and forgets what was
    /// stored for them.
    pub async fn reset(&self, jobs: &Jobs, keys: Option<Vec<String>>) -> Result<Arc<Settings>, AppError> {
        let _patching = self.patching.lock().await;
        let keys = keys.unwrap_or_else(|| self::keys(&self.defaults));
        let mut next = Settings::clone(&self.get());
        for key in &keys {
            restore(&mut next, &self.defaults, key)?;
        }
        check_retry(&next)?;
        let writes = keys.into_iter().map(StateWrite::DeleteSetting).collect();
        self.apply(jobs, next, writes).await
    }

    async fn apply(
        &self,
        jobs: &Jobs,
        next: Settings,
        writes: Vec<StateWrite>,
    ) -> Result<Arc<Settings>, AppError> {
        let next = Arc::new(next);
        jobs.state.commit(writes).await?;
        *self.current.write().expect("settings lock") = Arc::clone(&next);
        jobs.events.publish(DomainEvent::SettingsChanged);
        Ok(next)
    }
}

/// One write per key the patch sets.
fn writes(patch: &SettingsPatch) -> Vec<StateWrite> {
    as_map(patch)
        .into_iter()
        .map(|(key, value)| StateWrite::PutSetting {
            key,
            value: value.to_string(),
        })
        .collect()
}

fn keys(settings: &Settings) -> Vec<String> {
    as_map(&view(settings)).keys().cloned().collect()
}

/// A patch of the one stored key; an error when its text no longer parses.
fn single(key: &str, text: &str) -> Result<SettingsPatch, AppError> {
    let value: Value = serde_json::from_str(text).map_err(|error| invalid(key, &error.to_string()))?;
    let map = Map::from_iter([(key.to_owned(), value)]);
    serde_json::from_value(Value::Object(map)).map_err(|error| invalid(key, &error.to_string()))
}

fn as_map(value: &impl serde::Serialize) -> Map<String, Value> {
    match serde_json::to_value(value).expect("settings serialize") {
        Value::Object(map) => map,
        _ => unreachable!("settings serialize to an object"),
    }
}
