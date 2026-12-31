use super::bounds::{
    CAPTURE_MIN_SIZE, GLOBAL, IDLE_EXIT, MAX_ATTEMPTS, MIN_SEGMENT, PER_HOST, PER_JOB, READ_TIMEOUT,
    RETRY_BASE, RETRY_CAP, RETRY_MAX_AFTER, STALL_AFTER, WELCOME_VERSION,
};
use super::keys::{Key, Kind};
use super::parse::{
    choice, count, duration, extensions, folder, hosts, rate, rates, site_rules, size, unless_never,
};
use super::{categories, proxy};

pub(crate) const KEYS: &[Key] = &[
    Key {
        name: "connections.per_job",
        kind: Kind::Number,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.connections_per_job = usize::from(count(value, &PER_JOB)?);
            Ok(())
        },
    },
    Key {
        name: "connections.per_host",
        kind: Kind::Number,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.connections_per_host = usize::from(count(value, &PER_HOST)?);
            Ok(())
        },
    },
    Key {
        name: "connections.global",
        kind: Kind::Number,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.connections_global = usize::from(count(value, &GLOBAL)?);
            Ok(())
        },
    },
    Key {
        name: "connections.min_segment",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.min_segment = size(value, &MIN_SEGMENT)?;
            Ok(())
        },
    },
    Key {
        name: "connections.read_timeout",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.read_timeout = duration(value, &READ_TIMEOUT)?;
            Ok(())
        },
    },
    Key {
        name: "connections.stall_after",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.stall_after = duration(value, &STALL_AFTER)?;
            Ok(())
        },
    },
    Key {
        name: "retry.max_attempts",
        kind: Kind::Number,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.max_attempts = count(value, &MAX_ATTEMPTS)?;
            Ok(())
        },
    },
    Key {
        name: "retry.base",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.retry_base = duration(value, &RETRY_BASE)?;
            Ok(())
        },
    },
    Key {
        name: "retry.cap",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.retry_cap = duration(value, &RETRY_CAP)?;
            Ok(())
        },
    },
    Key {
        name: "retry.max_after",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.retry_max_after = duration(value, &RETRY_MAX_AFTER)?;
            Ok(())
        },
    },
    Key {
        name: "resume.on_remote_change",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.on_remote_change = choice(value)?;
            Ok(())
        },
    },
    Key {
        name: "storage.preallocate",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.preallocate = choice(value)?;
            Ok(())
        },
    },
    Key {
        name: "storage.conflict",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.conflict = choice(value)?;
            Ok(())
        },
    },
    Key {
        name: "storage.default_dir",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.default_dir = folder(value)?;
            Ok(())
        },
    },
    Key {
        name: "storage.sort_by_category",
        kind: Kind::Switch,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.sort_by_category = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "categories.builtin",
        kind: Kind::Json,
        kept_by_reset_all: true,
        set: |settings, value| {
            settings.categories.builtin = categories::builtin(value)?;
            Ok(())
        },
    },
    Key {
        name: "categories.user",
        kind: Kind::Json,
        kept_by_reset_all: true,
        set: |settings, value| {
            settings.categories.user = categories::user(value)?;
            Ok(())
        },
    },
    Key {
        name: "checksum.sidecar_discovery",
        kind: Kind::Switch,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.sidecar_discovery = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "history.retention",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            let text = value.as_str().ok_or("must be text such as \"30d\"")?;
            settings.history_retention = text.parse()?;
            Ok(())
        },
    },
    Key {
        name: "clipboard.enabled",
        kind: Kind::Switch,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.clipboard_enabled = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "clipboard.extensions",
        kind: Kind::List,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.clipboard_extensions = extensions(value)?;
            Ok(())
        },
    },
    Key {
        name: "update.check",
        kind: Kind::Switch,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.update_check = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "update.channel",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.update_channel = choice(value)?;
            Ok(())
        },
    },
    Key {
        name: "telemetry.crash_reports",
        kind: Kind::Switch,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.crash_reports = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "tls.insecure_hosts",
        kind: Kind::List,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.insecure_hosts = hosts(value)?;
            Ok(())
        },
    },
    proxy::MODE,
    proxy::KIND,
    proxy::HOST,
    proxy::PORT,
    proxy::REMOTE_DNS,
    proxy::USER,
    proxy::BYPASS,
    Key {
        name: "limits.download",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.download_limit = rate(value)?;
            Ok(())
        },
    },
    Key {
        name: "limits.presets",
        kind: Kind::List,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.limit_presets = rates(value)?;
            Ok(())
        },
    },
    Key {
        name: "engine.idle_exit",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.idle_exit = unless_never(value, |value| duration(value, &IDLE_EXIT))?;
            Ok(())
        },
    },
    Key {
        name: "plugins.allow_sideload",
        kind: Kind::Switch,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.allow_sideload = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "welcome.version",
        kind: Kind::Number,
        kept_by_reset_all: true,
        set: |settings, value| {
            settings.welcome_version = count(value, &WELCOME_VERSION)?;
            Ok(())
        },
    },
    Key {
        name: "capture.min_size",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.capture_min_size = size(value, &CAPTURE_MIN_SIZE)?;
            Ok(())
        },
    },
    Key {
        name: "capture.site_rules",
        kind: Kind::Json,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.capture_site_rules = site_rules(value)?;
            Ok(())
        },
    },
    Key {
        name: "experimental.torrent_dht",
        kind: Kind::Switch,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.experimental_torrent_dht = value.as_bool().ok_or("must be true or false")?;
            Ok(())
        },
    },
    Key {
        name: "capture.dialog",
        kind: Kind::Text,
        kept_by_reset_all: false,
        set: |settings, value| {
            settings.capture_dialog = choice(value)?;
            Ok(())
        },
    },
];
