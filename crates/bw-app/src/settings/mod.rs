//! The settings in effect, changed with `settings.patch` and
//! `settings.reset` while the engine runs (ARCHITECTURE §12.4). A change is
//! stored per key as its JSON value, in the layer between `config.toml` and
//! the `BITWIRE_*` variables; it applies to transfers that start after it.

mod bounds;
mod categories;
mod changed;
mod conflicts;
mod entries;
mod keys;
mod layers;
mod pairs;
mod parse;
mod password;
mod policy;
mod proxy;
mod stored;
mod table;
mod values;
mod view;

use std::sync::{Arc, RwLock};

use bw_core::api::settings::{SettingSources, SettingsPatch, SettingsView, StartWarning};
use bw_core::ports::{DomainEvent, StateWrite};
use serde_json::{Map, Value};
use tokio::sync::{Mutex, watch};

use crate::category;
use crate::engine::Shared;
use crate::jobs::Jobs;
use crate::{AppError, Engine, Settings};
pub(crate) use bounds::PER_JOB;
use keys::{KEYS, key};
use layers::Resolved;
pub use layers::{ConfigFile, Layers, NotPrivate};
use pairs::{Effect, warnings};
pub(crate) use parse::allowed_reason;
pub(crate) use password::{PasswordFacts, ProxyPassword, settle_at_start};
use stored::{Edit, Stored};
pub(crate) use values::{folder_problem, folder_reason};
use values::{invalid, refused_value, usable_folder};
use view::view;

/// Why the engine would refuse `value` for the setting `key`, by the key's
/// own rule, for a caller that could not read the value as the key's type;
/// none when the key is no setting or the rule takes it.
pub fn refusal_of(key: &str, value: &Value) -> Option<AppError> {
    let mut scratch = Settings::new(std::path::PathBuf::new());
    let refusal = (self::key(key)?.set)(&mut scratch, value).err()?;
    Some(refused_value(key, refusal))
}

/// The settings in effect, where each value comes from, and what the
/// stored values left out of them.
struct Effective {
    settings: Arc<Settings>,
    sources: SettingSources,
    start_warnings: Vec<StartWarning>,
}

struct Next {
    settings: Settings,
    sources: SettingSources,
    start_warnings: Vec<StartWarning>,
}

impl Next {
    fn new(effect: Effect, stored: &Stored, layers: &Resolved) -> Self {
        Self {
            start_warnings: warnings(&stored.held, &effect.aside),
            sources: layers.sources(&stored.values),
            settings: effect.settings,
        }
    }
}

/// The settings in effect each time they are read, for work that outlives
/// one read, such as a transfer's connections.
#[derive(Clone)]
pub(crate) struct SettingsReader(Arc<RwLock<Effective>>);

impl SettingsReader {
    pub fn get(&self) -> Arc<Settings> {
        Arc::clone(&self.0.read().expect("settings lock").settings)
    }
}

pub(crate) struct LiveSettings {
    current: Arc<RwLock<Effective>>,
    layers: Resolved,
    /// The stored values by key; held for a whole change, so the stored
    /// values and the ones in effect match.
    stored: Mutex<Stored>,
    /// `telemetry.crash_reports` in effect, told to each change.
    crash_reports: watch::Sender<bool>,
    config_warning: Option<StartWarning>,
}

impl LiveSettings {
    /// `defaults` with `layers` and the stored values over them. Refuses a
    /// layer value this build does not accept, and keys checked together
    /// that the layers alone make disagree; a stored value it does not
    /// accept is left out instead, and so are the stored values of keys
    /// that disagree once every stored value is read.
    pub async fn load(jobs: &Jobs, defaults: Settings, layers: Layers) -> Result<Self, AppError> {
        let config_warning = layers.file.as_ref().and_then(ConfigFile::start_warning);
        let mut layers = Resolved::new(defaults, layers)?;
        layers.build(&Map::new())?;
        let mut values = read_stored(jobs, &layers).await?;
        let held = layers.settle(&mut values)?;
        let stored = Stored { values, held };
        let next = Next::new(layers.effective(&stored.values)?, &stored, &layers);
        let crash_reports = watch::Sender::new(next.settings.crash_reports);
        Ok(Self {
            config_warning,
            current: Arc::new(RwLock::new(Effective {
                settings: Arc::new(next.settings),
                sources: next.sources,
                start_warnings: next.start_warnings,
            })),
            layers,
            stored: Mutex::new(stored),
            crash_reports,
        })
    }

    pub fn get(&self) -> Arc<Settings> {
        Arc::clone(&self.current.read().expect("settings lock").settings)
    }

    pub fn reader(&self) -> SettingsReader {
        SettingsReader(Arc::clone(&self.current))
    }

    /// The settings in effect with the layer of each value, and `password`.
    fn view_with(&self, password: PasswordFacts) -> SettingsView {
        let current = self.current.read().expect("settings lock");
        SettingsView {
            policy: self.layers.policy(),
            start_warnings: self
                .config_warning
                .iter()
                .chain(&current.start_warnings)
                .cloned()
                .collect(),
            ..view(&current.settings, current.sources.clone(), password)
        }
    }

    /// Checks every value, stores the changed keys, then puts them in
    /// effect. Refuses a key a variable or flag sets.
    pub async fn patch(&self, shared: &Shared, patch: &SettingsPatch) -> Result<SettingsView, AppError> {
        let mut stored = self.stored.lock().await;
        let changes = as_map(patch);
        for name in changes.keys() {
            self.layers.check_changeable(name)?;
        }
        let edit = Edit {
            set: changes,
            removed: Vec::new(),
        };
        let next_stored = stored.after(&edit);
        let effect = self
            .layers
            .change(&self.get(), &next_stored.values, &edit.keys())?;
        let storage = shared.storage.as_ref();
        if patch.default_dir.is_some() {
            usable_folder(storage, &effect.settings.default_dir).await?;
        }
        let whole = self.layers.build(&next_stored.values)?;
        categories::usable_folders(storage, patch, &whole.categories).await?;
        let next = Next::new(effect, &next_stored, &self.layers);
        self.apply(shared, next, writes(edit.set)).await?;
        *stored = next_stored;
        drop(stored);
        Ok(self.view(&shared.proxy_password))
    }

    /// Forgets what was stored for `keys`, or every key but the category
    /// lists and `welcome.version`, so the file's value or the default
    /// applies; a key a variable or flag sets keeps that value. Refuses a
    /// named key the policy locks; resetting every key leaves those as the
    /// policy sets them.
    pub async fn reset(&self, shared: &Shared, keys: Option<Vec<String>>) -> Result<SettingsView, AppError> {
        let mut stored = self.stored.lock().await;
        let explicit = keys.is_some();
        let keys = keys.unwrap_or_else(every_preference);
        for name in &keys {
            key(name).ok_or_else(|| invalid(name, "is not a setting"))?;
            if explicit {
                self.layers.check_resettable(name)?;
            }
        }
        let edit = Edit {
            removed: keys,
            ..Edit::default()
        };
        let next_stored = stored.after(&edit);
        let effect = self
            .layers
            .change(&self.get(), &next_stored.values, &edit.keys())?;
        let next = Next::new(effect, &next_stored, &self.layers);
        let writes = edit.removed.into_iter().map(StateWrite::DeleteSetting).collect();
        self.apply(shared, next, writes).await?;
        *stored = next_stored;
        drop(stored);
        Ok(self.view(&shared.proxy_password))
    }

    /// Stores `writes`, with the password's mark when the proxy changes,
    /// and hands the jobs of a category `next` drops back to the rules,
    /// then puts `next` in effect, all under the jobs lock: a job stored
    /// after it is checked against `next`.
    async fn apply(&self, shared: &Shared, next: Next, mut writes: Vec<StateWrite>) -> Result<(), AppError> {
        let Next {
            settings,
            sources,
            start_warnings,
        } = next;
        let jobs = &shared.jobs;
        let held = jobs.hold().await;
        let crash_reports = settings.crash_reports;
        let mark = shared.proxy_password.after_write(&settings.proxy);
        writes.extend(mark.as_ref().map(password::Mark::write));
        let removed = category::removed(&self.get().categories, &settings.categories);
        let regained = category::regained(&*jobs.state, &removed, &settings).await?;
        writes.extend(regained.iter().map(|job| StateWrite::put_job(job.clone())));
        held.commit(writes).await?;
        *self.current.write().expect("settings lock") = Effective {
            settings: Arc::new(settings),
            sources,
            start_warnings,
        };
        mark.into_iter().for_each(|mark| shared.proxy_password.keep(mark));
        self.crash_reports.send_replace(crash_reports);
        drop(held);
        jobs.events.publish(DomainEvent::SettingsChanged);
        for job in regained {
            jobs.events.publish(DomainEvent::JobUpdated {
                job: job.id,
                has_moved: true,
            });
        }
        Ok(())
    }
}

impl Engine {
    /// Whether `telemetry.crash_reports` is on, now and at each change:
    /// for the process running the engine, whose panic hook writes crash
    /// reports only while it is.
    pub fn crash_reports(&self) -> watch::Receiver<bool> {
        self.core.shared.settings.crash_reports.subscribe()
    }
}

/// Each stored value its key's own rule takes, read one key at a time;
/// the rules between keys are checked once all are read.
async fn read_stored(jobs: &Jobs, layers: &Resolved) -> Result<Map<String, Value>, AppError> {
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
        if layers.build(&with_key).is_ok() {
            stored = with_key;
        }
    }
    Ok(stored)
}

/// Every key a reset that names none clears: all but those it leaves.
fn every_preference() -> Vec<String> {
    let preferences = KEYS.iter().filter(|key| !key.kept_by_reset_all);
    preferences.map(|key| key.name.to_owned()).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_of_every_key_leaves_the_categories_and_the_welcome_flow() {
        let kept: Vec<&str> = KEYS
            .iter()
            .filter(|key| key.kept_by_reset_all)
            .map(|key| key.name)
            .collect();

        assert_eq!(kept, ["categories.builtin", "categories.user", "welcome.version"]);
    }
}
