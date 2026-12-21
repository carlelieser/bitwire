//! The engine settings by key (ARCHITECTURE §12.4): the one table every
//! layer is read and checked through.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bw_core::api::settings::{SettingSources, SettingsView};
use bw_core::ports::{StorageErrorKind, StoragePort};
use bw_core::units::{format_duration, format_size, parse_duration, parse_size};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{AppError, Settings};

const PER_JOB: RangeInclusive<u16> = 1..=32;
const PER_HOST: RangeInclusive<u16> = 1..=64;
const GLOBAL: RangeInclusive<u16> = 1..=256;
const MIN_SEGMENT: RangeInclusive<u64> = 256 * 1024..=16 * 1024 * 1024;
const READ_TIMEOUT: RangeInclusive<Duration> = Duration::from_secs(5)..=Duration::from_secs(600);
const STALL_AFTER: RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(600);
const MAX_ATTEMPTS: RangeInclusive<u32> = 0..=50;
const RETRY_BASE: RangeInclusive<Duration> = Duration::from_millis(100)..=Duration::from_secs(3_600);
const RETRY_CAP: RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(86_400);
const RETRY_MAX_AFTER: RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(86_400);

/// How a value is written where every value is text: a variable or a flag.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Number,
    Switch,
    Text,
}

/// The reason a value is refused, without the key.
pub(crate) type Reason = String;

pub(crate) struct Key {
    pub name: &'static str,
    pub kind: Kind,
    /// Checks `value` and puts it in effect.
    pub set: fn(&mut Settings, &Value) -> Result<(), Reason>,
}

pub(crate) const KEYS: &[Key] = &[
    Key {
        name: "connections.per_job",
        kind: Kind::Number,
        set: |settings, value| {
            settings.connections_per_job = usize::from(count(value, &PER_JOB)?);
            Ok(())
        },
    },
    Key {
        name: "connections.per_host",
        kind: Kind::Number,
        set: |settings, value| {
            settings.connections_per_host = usize::from(count(value, &PER_HOST)?);
            Ok(())
        },
    },
    Key {
        name: "connections.global",
        kind: Kind::Number,
        set: |settings, value| {
            settings.connections_global = usize::from(count(value, &GLOBAL)?);
            Ok(())
        },
    },
    Key {
        name: "connections.min_segment",
        kind: Kind::Text,
        set: |settings, value| {
            settings.min_segment = size(value, &MIN_SEGMENT)?;
            Ok(())
        },
    },
    Key {
        name: "connections.read_timeout",
        kind: Kind::Text,
        set: |settings, value| {
            settings.read_timeout = duration(value, &READ_TIMEOUT)?;
            Ok(())
        },
    },
    Key {
        name: "connections.stall_after",
        kind: Kind::Text,
        set: |settings, value| {
            settings.stall_after = duration(value, &STALL_AFTER)?;
            Ok(())
        },
    },
    Key {
        name: "retry.max_attempts",
        kind: Kind::Number,
        set: |settings, value| {
            settings.max_attempts = count(value, &MAX_ATTEMPTS)?;
            Ok(())
        },
    },
    Key {
        name: "retry.base",
        kind: Kind::Text,
        set: |settings, value| {
            settings.retry_base = duration(value, &RETRY_BASE)?;
            Ok(())
        },
    },
    Key {
        name: "retry.cap",
        kind: Kind::Text,
        set: |settings, value| {
            settings.retry_cap = duration(value, &RETRY_CAP)?;
            Ok(())
        },
    },
    Key {
        name: "retry.max_after",
        kind: Kind::Text,
        set: |settings, value| {
            settings.retry_max_after = duration(value, &RETRY_MAX_AFTER)?;
            Ok(())
        },
    },
    Key {
        name: "resume.on_remote_change",
        kind: Kind::Text,
        set: |settings, value| {
            settings.on_remote_change = choice(value)?;
            Ok(())
        },
    },
    Key {
        name: "storage.preallocate",
        kind: Kind::Text,
        set: |settings, value| {
            settings.preallocate = choice(value)?;
            Ok(())
        },
    },
    Key {
        name: "storage.default_dir",
        kind: Kind::Text,
        set: |settings, value| {
            settings.default_dir = folder(value)?;
            Ok(())
        },
    },
    Key {
        name: "update.check",
        kind: Kind::Switch,
        set: |settings, value| {
            settings.update_check = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "update.channel",
        kind: Kind::Text,
        set: |settings, value| {
            settings.update_channel = choice(value)?;
            Ok(())
        },
    },
];

pub(crate) fn key(name: &str) -> Option<&'static Key> {
    KEYS.iter().find(|key| key.name == name)
}

pub(crate) fn view(settings: &Settings, sources: SettingSources) -> SettingsView {
    SettingsView {
        connections_per_job: u16::try_from(settings.connections_per_job).unwrap_or(u16::MAX),
        connections_per_host: u16::try_from(settings.connections_per_host).unwrap_or(u16::MAX),
        connections_global: u16::try_from(settings.connections_global).unwrap_or(u16::MAX),
        min_segment: format_size(settings.min_segment),
        read_timeout: format_duration(settings.read_timeout),
        stall_after: format_duration(settings.stall_after),
        max_attempts: settings.max_attempts,
        retry_base: format_duration(settings.retry_base),
        retry_cap: format_duration(settings.retry_cap),
        retry_max_after: format_duration(settings.retry_max_after),
        on_remote_change: settings.on_remote_change,
        preallocate: settings.preallocate,
        default_dir: settings.default_dir.display().to_string(),
        update_check: settings.update_check,
        update_channel: settings.update_channel,
        sources,
    }
}

/// The check across keys, once every layer is applied.
pub(crate) fn check_across(settings: &Settings) -> Result<(), AppError> {
    if settings.retry_base > settings.retry_cap {
        return Err(invalid("retry.base", "is longer than retry.cap"));
    }
    if settings.stall_after >= settings.read_timeout {
        return Err(invalid(
            "connections.stall_after",
            "is not shorter than connections.read_timeout",
        ));
    }
    Ok(())
}

/// Refuses a folder that is missing or cannot be written to.
pub(crate) async fn usable_folder(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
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

pub(crate) fn invalid(key: &str, reason: &str) -> AppError {
    AppError::InvalidInput(format!("{key} {reason}"))
}

fn count<T>(value: &Value, range: &RangeInclusive<T>) -> Result<T, Reason>
where
    T: TryFrom<u64> + PartialOrd + std::fmt::Debug,
{
    let out_of_range = || format!("must be from {:?} to {:?}", range.start(), range.end());
    let number = value.as_u64().ok_or_else(|| match value {
        Value::Number(_) => out_of_range(),
        _ => "must be a whole number".to_owned(),
    })?;
    let number = T::try_from(number).map_err(|_| out_of_range())?;
    within(number, range)
}

fn size(value: &Value, range: &RangeInclusive<u64>) -> Result<u64, Reason> {
    let text = value.as_str().ok_or("must be text such as \"1MiB\"")?;
    within(parse_size(text).ok_or("is not a size")?, range)
}

fn duration(value: &Value, range: &RangeInclusive<Duration>) -> Result<Duration, Reason> {
    let not_a_duration = "is not a duration such as 500ms, 1s, or 5m";
    let text = value.as_str().ok_or(not_a_duration)?;
    within(parse_duration(text).ok_or(not_a_duration)?, range)
}

fn choice<T: DeserializeOwned>(value: &Value) -> Result<T, Reason> {
    serde_json::from_value(value.clone()).map_err(|error| error.to_string())
}

fn folder(value: &Value) -> Result<PathBuf, Reason> {
    let folder = PathBuf::from(value.as_str().ok_or("must be text")?);
    if folder.is_absolute() {
        return Ok(folder);
    }
    Err("is not an absolute path".to_owned())
}

fn within<T: PartialOrd + std::fmt::Debug>(value: T, range: &RangeInclusive<T>) -> Result<T, Reason> {
    if range.contains(&value) {
        return Ok(value);
    }
    Err(format!("must be from {:?} to {:?}", range.start(), range.end()))
}
