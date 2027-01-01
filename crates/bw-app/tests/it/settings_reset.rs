use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup, folder};
use bw_app::{AddJob, AppError, Settings};
use bw_core::api::capture::{CaptureDialog, SiteRule, SiteRuleView};
use bw_core::api::settings::{
    CategorySetting, RemoteChange, SettingLayer, SettingSource, SettingsPatch, SettingsView, UpdateChannel,
};
use bw_core::category::builtin_defaults;
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{Preallocate, StatePort};
use bw_core::proxy::{ProxyKind, ProxyMode};
use bw_testkit::fakes::MemoryState;

fn patch() -> SettingsPatch {
    SettingsPatch::default()
}

fn reversed_builtins() -> Vec<CategorySetting> {
    builtin_defaults()
        .iter()
        .rev()
        .map(CategorySetting::from)
        .collect()
}

fn isos() -> CategorySetting {
    CategorySetting {
        id: "isos".to_owned(),
        name: "ISOs".to_owned(),
        extensions: vec!["iso".to_owned()],
        folder: None,
    }
}

async fn changed() -> (Arc<MemoryState>, Fixture) {
    let state = Arc::new(MemoryState::default());
    let setup = Setup {
        state: Arc::clone(&state),
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    fixture.engine.patch_settings(&every_key()).await.expect("patch");
    (state, fixture)
}

fn every_key() -> SettingsPatch {
    let mut patch = every_other_key();
    patch.capture_min_size = Some("4MiB".to_owned());
    patch.capture_site_rules = Some(vec![site_rule()]);
    patch.capture_dialog = Some(CaptureDialog::Always);
    patch
}

fn every_other_key() -> SettingsPatch {
    SettingsPatch {
        connections_per_job: Some(4),
        connections_per_host: Some(6),
        connections_global: Some(100),
        min_segment: Some("4MiB".to_owned()),
        read_timeout: Some("1m".to_owned()),
        stall_after: Some("20s".to_owned()),
        max_attempts: Some(3),
        retry_base: Some("2s".to_owned()),
        retry_cap: Some("4s".to_owned()),
        retry_max_after: Some("2h".to_owned()),
        on_remote_change: Some(RemoteChange::Fail),
        preallocate: Some(Preallocate::Full),
        conflict: Some(ConflictPolicy::Overwrite),
        default_dir: Some(folder().join("elsewhere").display().to_string()),
        sidecar_discovery: Some(true),
        history_retention: Some("30d".to_owned()),
        clipboard_enabled: Some(true),
        clipboard_extensions: Some(vec!["pdf".to_owned()]),
        update_check: Some(false),
        update_channel: Some(UpdateChannel::Beta),
        crash_reports: Some(true),
        insecure_hosts: Some(vec!["nas.local".to_owned()]),
        proxy_mode: Some(ProxyMode::Manual),
        proxy_type: Some(ProxyKind::Socks5),
        proxy_host: Some(Some("proxy.example".to_owned())),
        proxy_port: Some(Some(1080)),
        proxy_remote_dns: Some(false),
        proxy_user: Some(Some("person".to_owned())),
        proxy_bypass: Some(vec![".internal.example".to_owned()]),
        download_limit: Some(Some("5MB".to_owned())),
        limit_presets: Some(vec!["2MB".to_owned()]),
        idle_exit: Some("never".to_owned()),
        allow_sideload: Some(false),
        welcome_version: Some(1),
        sort_by_category: Some(true),
        categories_builtin: Some(reversed_builtins()),
        categories_user: Some(vec![isos()]),
        ..patch()
    }
}

fn site_rule() -> SiteRuleView {
    SiteRuleView {
        site: "example.com".to_owned(),
        rule: SiteRule::Never,
    }
}

#[tokio::test(start_paused = true)]
async fn a_reset_forgets_the_stored_values_of_its_keys() {
    let (state, fixture) = changed().await;
    let before = fixture.engine.settings();

    let keys = [
        "connections.per_job",
        "connections.per_host",
        "connections.global",
    ];
    let keys = keys.map(str::to_owned).to_vec();
    let view = fixture.engine.reset_settings(Some(keys)).await.expect("reset");

    assert_eq!(view.connections.per_job, 8);
    assert_eq!(view.connections.per_host, 16);
    assert_eq!(view.connections.global, 64);
    assert_eq!(
        view.connections.min_segment, before.connections.min_segment,
        "other keys stay"
    );
    assert_eq!(fixture.engine.settings(), view);
    assert_eq!(state.setting("connections.per_job").await.expect("read"), None);
    assert_eq!(state.setting("connections.per_host").await.expect("read"), None);
    assert_eq!(state.setting("connections.global").await.expect("read"), None);
}

#[tokio::test(start_paused = true)]
async fn a_reset_without_keys_keeps_only_the_categories_and_the_welcome_flow() {
    let (state, fixture) = changed().await;

    let kept = fixture.engine.settings();

    let view = fixture.engine.reset_settings(None).await.expect("reset");

    let fresh = Setup {
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let defaults = Fixture::start_with(fresh, GatedProtocol::open()).await;
    let mut expected = SettingsView {
        categories: kept.categories,
        welcome: kept.welcome,
        ..defaults.engine.settings()
    };
    for key in ["categories.builtin", "categories.user", "welcome.version"] {
        let stored = SettingSource {
            layer: SettingLayer::Stored,
            origin: None,
        };
        expected.sources.insert(key.to_owned(), stored);
    }
    assert_eq!(view, expected);
    let catalogue = serde_json::to_value(&view).expect("view serializes");
    for key in catalogue.as_object().expect("an object").keys() {
        let kept = state.setting(key).await.expect("read").is_some();
        let named = ["categories.builtin", "categories.user", "welcome.version"].contains(&key.as_str());
        assert_eq!(kept, named, "{key}");
    }
    drop(fixture);
    let setup = Setup {
        state,
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let restarted = Fixture::start_with(setup, GatedProtocol::open()).await;
    assert_eq!(restarted.engine.settings(), view);
}

#[tokio::test(start_paused = true)]
async fn a_refused_reset_changes_nothing() {
    let (_, fixture) = changed().await;
    let cap = SettingsPatch {
        retry_base: Some("10m".to_owned()),
        retry_cap: Some("20m".to_owned()),
        ..patch()
    };
    let before = fixture.engine.patch_settings(&cap).await.expect("patch");

    for key in ["no.such_key", "retry.cap"] {
        let keys = vec!["connections.per_job".to_owned(), key.to_owned()];
        let refused = fixture.engine.reset_settings(Some(keys)).await;
        let is_refused = matches!(refused, Err(AppError::InvalidInput(_) | AppError::Pair { .. }));
        assert!(is_refused, "{key}");
    }

    assert_eq!(fixture.engine.settings(), before);
}

#[tokio::test(start_paused = true)]
async fn a_reset_without_keys_leaves_the_stored_categories_and_their_jobs() {
    let (state, fixture) = changed().await;
    let job = fixture
        .engine
        .add(AddJob {
            input: Locator::parse("https://example.com/ubuntu.iso").expect("URL"),
            directory: None,
            queue: None,
        })
        .await
        .expect("add");
    assert_eq!(job.placement.category, "isos");

    fixture.engine.reset_settings(None).await.expect("reset");

    assert_eq!(fixture.engine.job(job.id).await.expect("job").placement.category, "isos");
    assert!(state.setting("categories.user").await.expect("read").is_some());
    assert!(state.setting("categories.builtin").await.expect("read").is_some());
    assert_eq!(state.setting("connections.per_job").await.expect("read"), None);
}

#[tokio::test(start_paused = true)]
async fn a_reset_naming_a_category_list_clears_it() {
    let (_, fixture) = changed().await;
    let user = vec!["categories.user".to_owned()];
    let builtin = vec!["categories.builtin".to_owned()];

    let view = fixture.engine.reset_settings(Some(user)).await.expect("reset");
    assert_eq!(view.categories.user, Vec::new());
    assert_eq!(view.categories.builtin, reversed_builtins());

    let view = fixture.engine.reset_settings(Some(builtin)).await.expect("reset");
    let defaults: Vec<CategorySetting> = builtin_defaults().iter().map(CategorySetting::from).collect();
    assert_eq!(view.categories.builtin, defaults);
}
