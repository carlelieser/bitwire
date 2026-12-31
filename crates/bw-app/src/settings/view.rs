//! Each group is set in full by its own function, so the compiler still
//! checks that every field is set.

use std::time::Duration;

use bw_core::api::settings::{
    CaptureSettings, CategoriesSettings, CategorySetting, ChecksumSettings, ClipboardSettings,
    ConnectionsSettings, EngineSettings, ExperimentalSettings, HistorySettings, LimitsSettings,
    PluginsSettings, ProxySettings, ResumeSettings, RetrySettings, SettingSources, SettingsView,
    StorageSettings, TelemetrySettings, TlsSettings, UpdateSettings, WelcomeSettings,
};
use bw_core::category::Category;
use bw_core::units::{format_duration, format_rate, format_size};

use super::PasswordFacts;
use crate::Settings;

/// `password` is what the mark says of the manual proxy's password, which
/// the settings do not know.
pub(crate) fn view(settings: &Settings, sources: SettingSources, password: PasswordFacts) -> SettingsView {
    SettingsView {
        connections: connections(settings),
        retry: retry(settings),
        resume: resume(settings),
        storage: storage(settings),
        categories: categories(settings),
        checksum: checksum(settings),
        history: history(settings),
        clipboard: clipboard(settings),
        update: update(settings),
        telemetry: telemetry(settings),
        tls: tls(settings),
        proxy: proxy(settings, password),
        limits: limits(settings),
        engine: engine(settings),
        plugins: plugins(settings),
        welcome: welcome(settings),
        capture: capture(settings),
        experimental: experimental(settings),
        sources,
        policy: None,
        start_warnings: Vec::new(),
        default_dir_unusable: settings.default_dir.to_str().is_none(),
    }
}

fn connections(settings: &Settings) -> ConnectionsSettings {
    ConnectionsSettings {
        per_job: u16::try_from(settings.connections_per_job).unwrap_or(u16::MAX),
        per_host: u16::try_from(settings.connections_per_host).unwrap_or(u16::MAX),
        global: u16::try_from(settings.connections_global).unwrap_or(u16::MAX),
        min_segment: format_size(settings.min_segment),
        read_timeout: format_duration(settings.read_timeout),
        stall_after: format_duration(settings.stall_after),
    }
}

fn retry(settings: &Settings) -> RetrySettings {
    RetrySettings {
        max_attempts: settings.max_attempts,
        base: format_duration(settings.retry_base),
        cap: format_duration(settings.retry_cap),
        max_after: format_duration(settings.retry_max_after),
    }
}

fn resume(settings: &Settings) -> ResumeSettings {
    ResumeSettings {
        on_remote_change: settings.on_remote_change,
    }
}

fn storage(settings: &Settings) -> StorageSettings {
    StorageSettings {
        preallocate: settings.preallocate,
        conflict: settings.conflict,
        default_dir: settings.default_dir.to_str().unwrap_or_default().to_owned(),
        sort_by_category: settings.sort_by_category,
    }
}

fn categories(settings: &Settings) -> CategoriesSettings {
    CategoriesSettings {
        builtin: category_settings(&settings.categories.builtin),
        user: category_settings(&settings.categories.user),
    }
}

fn checksum(settings: &Settings) -> ChecksumSettings {
    ChecksumSettings {
        sidecar_discovery: settings.sidecar_discovery,
    }
}

fn history(settings: &Settings) -> HistorySettings {
    HistorySettings {
        retention: settings.history_retention.to_string(),
    }
}

fn clipboard(settings: &Settings) -> ClipboardSettings {
    ClipboardSettings {
        enabled: settings.clipboard_enabled,
        extensions: settings.clipboard_extensions.clone(),
    }
}

fn update(settings: &Settings) -> UpdateSettings {
    UpdateSettings {
        check: settings.update_check,
        channel: settings.update_channel,
    }
}

fn telemetry(settings: &Settings) -> TelemetrySettings {
    TelemetrySettings {
        crash_reports: settings.crash_reports,
    }
}

fn tls(settings: &Settings) -> TlsSettings {
    TlsSettings {
        insecure_hosts: settings.insecure_hosts.names().map(str::to_owned).collect(),
    }
}

fn proxy(settings: &Settings, password: PasswordFacts) -> ProxySettings {
    let proxy = &settings.proxy;
    ProxySettings {
        mode: proxy.mode,
        kind: proxy.kind,
        host: proxy.host.as_ref().map(ToString::to_string),
        port: proxy.port,
        remote_dns: proxy.remote_dns,
        user: proxy.user.clone(),
        password_saved: password.is_saved,
        password_removed: password.removed,
        bypass: proxy.bypass.entries().map(str::to_owned).collect(),
    }
}

fn limits(settings: &Settings) -> LimitsSettings {
    LimitsSettings {
        download: settings.download_limit.map(format_rate),
        presets: settings.limit_presets.iter().copied().map(format_rate).collect(),
    }
}

fn engine(settings: &Settings) -> EngineSettings {
    EngineSettings {
        idle_exit: idle_exit_text(settings.idle_exit),
    }
}

fn plugins(settings: &Settings) -> PluginsSettings {
    PluginsSettings {
        allow_sideload: settings.allow_sideload,
    }
}

fn welcome(settings: &Settings) -> WelcomeSettings {
    WelcomeSettings {
        version: settings.welcome_version,
    }
}

fn capture(settings: &Settings) -> CaptureSettings {
    CaptureSettings {
        min_size: format_size(settings.capture_min_size),
        site_rules: settings.capture_site_rules.clone(),
        dialog: settings.capture_dialog,
    }
}

fn experimental(settings: &Settings) -> ExperimentalSettings {
    ExperimentalSettings {
        torrent_dht: settings.experimental_torrent_dht,
    }
}

fn category_settings(categories: &[Category]) -> Vec<CategorySetting> {
    categories.iter().map(CategorySetting::from).collect()
}

fn idle_exit_text(idle_exit: Option<Duration>) -> String {
    idle_exit.map_or_else(|| "never".to_owned(), format_duration)
}
