//! The engine settings by key (ARCHITECTURE §12.4): the one table every
//! layer is read and checked through.

use std::ops::RangeInclusive;
use std::path::Path;
use std::time::Duration;

use bw_core::api::settings::{SettingSources, SettingsView};
use bw_core::ports::{StorageErrorKind, StoragePort};
use bw_core::units::{format_duration, format_rate, format_size};
use serde_json::Value;

use super::parse::{Refusal, choice, count, duration, extensions, folder, hosts, rate, rates, size};
use crate::{AppError, Settings};

pub(crate) const PER_JOB: RangeInclusive<u16> = 1..=32;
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
    /// Comma-separated; empty text is the empty list.
    List,
}

pub(crate) struct Key {
    pub name: &'static str,
    pub kind: Kind,
    /// Checks `value` and puts it in effect.
    pub set: fn(&mut Settings, &Value) -> Result<(), Refusal>,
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
        name: "storage.conflict",
        kind: Kind::Text,
        set: |settings, value| {
            settings.conflict = choice(value)?;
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
        name: "checksum.sidecar_discovery",
        kind: Kind::Switch,
        set: |settings, value| {
            settings.sidecar_discovery = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "clipboard.enabled",
        kind: Kind::Switch,
        set: |settings, value| {
            settings.clipboard_enabled = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "clipboard.extensions",
        kind: Kind::List,
        set: |settings, value| {
            settings.clipboard_extensions = extensions(value)?;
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
    Key {
        name: "tls.insecure_hosts",
        kind: Kind::List,
        set: |settings, value| {
            settings.insecure_hosts = hosts(value)?;
            Ok(())
        },
    },
    Key {
        name: "limits.download",
        kind: Kind::Text,
        set: |settings, value| {
            settings.download_limit = rate(value)?;
            Ok(())
        },
    },
    Key {
        name: "limits.presets",
        kind: Kind::List,
        set: |settings, value| {
            settings.limit_presets = rates(value)?;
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
        conflict: settings.conflict,
        default_dir: settings.default_dir.display().to_string(),
        sidecar_discovery: settings.sidecar_discovery,
        clipboard_enabled: settings.clipboard_enabled,
        clipboard_extensions: settings.clipboard_extensions.clone(),
        update_check: settings.update_check,
        update_channel: settings.update_channel,
        insecure_hosts: settings.insecure_hosts.names().map(str::to_owned).collect(),
        download_limit: settings.download_limit.map(format_rate),
        limit_presets: settings.limit_presets.iter().copied().map(format_rate).collect(),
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

/// A refused value of `key`; a speed limit's carries its field and rule.
pub(crate) fn refused_value(key: &str, refusal: Refusal) -> AppError {
    match refusal {
        Refusal::Reason(reason) => invalid(key, &reason),
        Refusal::Limit(refusal) => AppError::Limit(refusal),
    }
}
