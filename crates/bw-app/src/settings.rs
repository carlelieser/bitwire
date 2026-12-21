//! The settings in effect, changed with `settings.patch` and
//! `settings.reset` while the engine
//! runs (ARCHITECTURE §12.4). Each key is stored as its JSON value; a
//! change applies to transfers that start after it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use bw_core::api::settings::{SettingsPatch, SettingsView};
use bw_core::ports::{DomainEvent, StateWrite, StorageErrorKind, StoragePort};
use bw_core::units::{format_duration, format_size, parse_duration, parse_size};
use serde_json::{Map, Value};
use tokio::sync::Mutex;

use crate::jobs::Jobs;
use crate::{AppError, Settings};

const PER_JOB: std::ops::RangeInclusive<u16> = 1..=32;
const PER_HOST: std::ops::RangeInclusive<u16> = 1..=64;
const GLOBAL: std::ops::RangeInclusive<u16> = 1..=256;
const MIN_SEGMENT: std::ops::RangeInclusive<u64> = 256 * 1024..=16 * 1024 * 1024;
const MAX_ATTEMPTS: std::ops::RangeInclusive<u32> = 0..=50;
const RETRY_BASE: std::ops::RangeInclusive<Duration> =
    Duration::from_millis(100)..=Duration::from_secs(3_600);
const RETRY_CAP: std::ops::RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(86_400);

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

pub(crate) fn view(settings: &Settings) -> SettingsView {
    SettingsView {
        connections_per_job: u16::try_from(settings.connections_per_job).unwrap_or(u16::MAX),
        connections_per_host: u16::try_from(settings.connections_per_host).unwrap_or(u16::MAX),
        connections_global: u16::try_from(settings.connections_global).unwrap_or(u16::MAX),
        min_segment: format_size(settings.min_segment),
        max_attempts: settings.max_attempts,
        retry_base: format_duration(settings.retry_base),
        retry_cap: format_duration(settings.retry_cap),
        on_remote_change: settings.on_remote_change,
        preallocate: settings.preallocate,
        default_dir: settings.default_dir.display().to_string(),
        update_check: settings.update_check,
        update_channel: settings.update_channel,
    }
}

/// `settings` with `patch` applied, or the first value out of range.
pub(crate) fn patched(settings: &Settings, patch: &SettingsPatch) -> Result<Settings, AppError> {
    let mut next = settings.clone();
    if let Some(count) = patch.connections_per_job {
        next.connections_per_job = usize::from(within("connections.per_job", count, &PER_JOB)?);
    }
    if let Some(count) = patch.connections_per_host {
        next.connections_per_host = usize::from(within("connections.per_host", count, &PER_HOST)?);
    }
    if let Some(count) = patch.connections_global {
        next.connections_global = usize::from(within("connections.global", count, &GLOBAL)?);
    }
    if let Some(text) = &patch.min_segment {
        let size = parse_size(text).ok_or_else(|| invalid("connections.min_segment", "is not a size"))?;
        next.min_segment = within("connections.min_segment", size, &MIN_SEGMENT)?;
    }
    if let Some(count) = patch.max_attempts {
        next.max_attempts = within("retry.max_attempts", count, &MAX_ATTEMPTS)?;
    }
    if let Some(text) = &patch.retry_base {
        next.retry_base = within("retry.base", duration("retry.base", text)?, &RETRY_BASE)?;
    }
    if let Some(text) = &patch.retry_cap {
        next.retry_cap = within("retry.cap", duration("retry.cap", text)?, &RETRY_CAP)?;
    }
    check_retry(&next)?;
    next.on_remote_change = patch.on_remote_change.unwrap_or(next.on_remote_change);
    next.preallocate = patch.preallocate.unwrap_or(next.preallocate);
    next.update_check = patch.update_check.unwrap_or(next.update_check);
    next.update_channel = patch.update_channel.unwrap_or(next.update_channel);
    if let Some(folder) = &patch.default_dir {
        next.default_dir = folder_setting(folder)?;
    }
    Ok(next)
}

fn restore(settings: &mut Settings, defaults: &Settings, key: &str) -> Result<(), AppError> {
    match key {
        "connections.per_job" => settings.connections_per_job = defaults.connections_per_job,
        "connections.per_host" => settings.connections_per_host = defaults.connections_per_host,
        "connections.global" => settings.connections_global = defaults.connections_global,
        "connections.min_segment" => settings.min_segment = defaults.min_segment,
        "retry.max_attempts" => settings.max_attempts = defaults.max_attempts,
        "retry.base" => settings.retry_base = defaults.retry_base,
        "retry.cap" => settings.retry_cap = defaults.retry_cap,
        "resume.on_remote_change" => settings.on_remote_change = defaults.on_remote_change,
        "storage.preallocate" => settings.preallocate = defaults.preallocate,
        "storage.default_dir" => settings.default_dir.clone_from(&defaults.default_dir),
        "update.check" => settings.update_check = defaults.update_check,
        "update.channel" => settings.update_channel = defaults.update_channel,
        _ => return Err(invalid(key, "is not a setting")),
    }
    Ok(())
}

fn check_retry(settings: &Settings) -> Result<(), AppError> {
    if settings.retry_base > settings.retry_cap {
        return Err(invalid("retry.base", "is longer than retry.cap"));
    }
    Ok(())
}

/// Refuses a folder that is missing or cannot be written to.
async fn usable_folder(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
    let Err(error) = storage.check_folder(folder).await else {
        return Ok(());
    };
    let reason = match error.kind {
        StorageErrorKind::NotFound => "is not an existing folder",
        StorageErrorKind::PermissionDenied => "is not writable",
        _ => return Err(AppError::Storage(error)),
    };
    Err(invalid("storage.default_dir", reason))
}

fn folder_setting(text: &str) -> Result<PathBuf, AppError> {
    let folder = PathBuf::from(text);
    if folder.is_absolute() {
        return Ok(folder);
    }
    Err(invalid("storage.default_dir", "is not an absolute path"))
}

fn within<T: PartialOrd + std::fmt::Debug>(
    key: &str,
    value: T,
    range: &std::ops::RangeInclusive<T>,
) -> Result<T, AppError> {
    if range.contains(&value) {
        return Ok(value);
    }
    let reason = format!("must be from {:?} to {:?}", range.start(), range.end());
    Err(invalid(key, &reason))
}

fn duration(key: &str, text: &str) -> Result<Duration, AppError> {
    parse_duration(text).ok_or_else(|| invalid(key, "is not a duration such as 500ms, 1s, or 5m"))
}

fn invalid(key: &str, reason: &str) -> AppError {
    AppError::InvalidInput(format!("{key} {reason}"))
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
