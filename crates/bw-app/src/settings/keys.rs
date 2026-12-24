//! The engine settings by key (ARCHITECTURE §12.4): the one table every
//! layer is read and checked through.

use std::ops::RangeInclusive;
use std::time::Duration;

use bw_core::api::settings::MAX_CONNECTIONS_PER_JOB;
use serde_json::Value;

use super::categories;
use super::parse::{
    Refusal, choice, count, duration, extensions, folder, hosts, rate, rates, size, unless_never,
};
use crate::Settings;

pub(crate) const PER_JOB: RangeInclusive<u16> = 1..=MAX_CONNECTIONS_PER_JOB;
const PER_HOST: RangeInclusive<u16> = 1..=64;
const GLOBAL: RangeInclusive<u16> = 1..=256;
const MIN_SEGMENT: RangeInclusive<u64> = 256 * 1024..=16 * 1024 * 1024;
const READ_TIMEOUT: RangeInclusive<Duration> = Duration::from_secs(5)..=Duration::from_secs(600);
const STALL_AFTER: RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(600);
const MAX_ATTEMPTS: RangeInclusive<u32> = 0..=50;
const RETRY_BASE: RangeInclusive<Duration> = Duration::from_millis(100)..=Duration::from_secs(3_600);
const RETRY_CAP: RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(86_400);
const RETRY_MAX_AFTER: RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(86_400);
const IDLE_EXIT: RangeInclusive<Duration> = Duration::from_secs(60)..=Duration::from_secs(86_400);

pub(crate) use bw_core::api::settings::SettingKind as Kind;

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
        name: "storage.sort_by_category",
        kind: Kind::Switch,
        set: |settings, value| {
            settings.sort_by_category = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "categories.builtin",
        kind: Kind::Json,
        set: |settings, value| {
            settings.categories.builtin = categories::builtin(value)?;
            Ok(())
        },
    },
    Key {
        name: "categories.user",
        kind: Kind::Json,
        set: |settings, value| {
            settings.categories.user = categories::user(value)?;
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
        name: "history.retention",
        kind: Kind::Text,
        set: |settings, value| {
            let text = value.as_str().ok_or("must be text such as \"30d\"")?;
            settings.history_retention = text.parse()?;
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
    Key {
        name: "engine.idle_exit",
        kind: Kind::Text,
        set: |settings, value| {
            settings.idle_exit = unless_never(value, |value| duration(value, &IDLE_EXIT))?;
            Ok(())
        },
    },
    Key {
        name: "plugins.allow_sideload",
        kind: Kind::Switch,
        set: |settings, value| {
            settings.allow_sideload = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
];

pub(crate) fn key(name: &str) -> Option<&'static Key> {
    KEYS.iter().find(|key| key.name == name)
}

/// Whether `name` holds what the person made, not a preference: a reset of
/// every key leaves it, and only a reset that names it clears it.
pub(crate) fn is_persons_data(name: &str) -> bool {
    matches!(name, "categories.builtin" | "categories.user")
}

#[cfg(test)]
mod tests {
    use bw_core::api::settings::SETTING_KINDS;

    use super::*;

    #[test]
    fn the_keys_are_those_the_command_line_writes_as_text() {
        let keys: Vec<_> = KEYS.iter().map(|key| (key.name, key.kind)).collect();

        assert_eq!(keys, SETTING_KINDS);
    }

    #[test]
    fn only_the_two_category_lists_are_the_persons_data() {
        let kept: Vec<&str> = KEYS
            .iter()
            .map(|key| key.name)
            .filter(|name| is_persons_data(name))
            .collect();

        assert_eq!(kept, ["categories.builtin", "categories.user"]);
    }
}
