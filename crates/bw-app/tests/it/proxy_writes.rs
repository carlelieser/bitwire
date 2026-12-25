//! The proxy's write rule (ARCHITECTURE §12.4): a patch or reset is
//! refused for manual mode without a host or port only when it takes the
//! proxy in effect from usable or off into that state; one that leaves it
//! as it was, or mends it a key at a time, is accepted. Set so by a layer
//! no write changes, the engine starts, fails closed, and warns once.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use crate::support::Fixture;
use crate::support::fixed_proxy::{
    ORIGIN, host_and_port, manual_by_policy, proxy_10_0_0_1, refusal, start, stored, used,
};
use bw_app::{AppError, ConfigFile, Layers, StartWarning};
use bw_core::api::settings::SettingsPatch;
use bw_core::proxy::{ProxyField, ProxyKind, ProxyMode, ProxyUse};
use serde_json::{Value, json};
use tokio::sync::broadcast::error::TryRecvError;

fn file_of(values: Value) -> Layers {
    let Value::Object(values) = values else {
        panic!("an object");
    };
    let file = ConfigFile {
        path: PathBuf::from("/etc/bitwire/config.toml"),
        values,
        ..ConfigFile::default()
    };
    Layers {
        file: Some(file),
        ..Layers::default()
    }
}

fn manual_by_variable() -> Layers {
    Layers {
        environment: vec![("BITWIRE_PROXY_MODE".to_owned(), OsString::from("manual"))],
        ..Layers::default()
    }
}

async fn reset_refusal(fixture: &Fixture, keys: Option<Vec<String>>) -> String {
    match fixture.engine.reset_settings(keys).await {
        Err(AppError::Proxy { reason, .. }) => reason,
        other => panic!("not refused for the proxy: {other:?}"),
    }
}

fn host_and_port_stored() -> Value {
    json!({ "proxy.manual.host": "10.0.0.1", "proxy.manual.port": 3128 })
}

#[tokio::test(start_paused = true)]
async fn a_reset_of_every_key_that_changes_no_proxy_in_effect_is_accepted() {
    for layers in [manual_by_policy(), manual_by_variable()] {
        let fixture = start(layers, Arc::default()).await;

        fixture.engine.reset_settings(None).await.expect("accepted");

        assert_eq!(used(&fixture).await, ProxyUse::Unusable);
    }
}

#[tokio::test(start_paused = true)]
async fn a_reset_of_every_key_that_forgets_a_fixed_manual_modes_host_and_port_is_refused() {
    for layers in [manual_by_policy(), manual_by_variable()] {
        let fixture = start(layers, stored(host_and_port_stored()).await).await;

        let reason = reset_refusal(&fixture, None).await;

        assert!(
            reason.starts_with("proxy.mode is manual without proxy.manual.host"),
            "{reason}"
        );
        assert_eq!(used(&fixture).await, proxy_10_0_0_1());
    }
}

#[tokio::test(start_paused = true)]
async fn the_host_alone_is_accepted_under_a_policy_manual_mode_and_still_fails_closed() {
    let fixture = start(manual_by_policy(), Arc::default()).await;
    let host = SettingsPatch {
        proxy_host: Some(Some("10.0.0.1".to_owned())),
        ..SettingsPatch::default()
    };

    fixture.engine.patch_settings(&host).await.expect("accepted");

    assert_eq!(used(&fixture).await, ProxyUse::Unusable);
}

#[tokio::test(start_paused = true)]
async fn the_port_alone_after_the_host_is_accepted_and_the_proxy_is_used() {
    let state = stored(json!({ "proxy.manual.host": "10.0.0.1" })).await;
    let fixture = start(manual_by_policy(), state).await;
    let port = SettingsPatch {
        proxy_port: Some(Some(3128)),
        ..SettingsPatch::default()
    };

    fixture.engine.patch_settings(&port).await.expect("accepted");

    assert_eq!(used(&fixture).await, proxy_10_0_0_1());
}

#[tokio::test(start_paused = true)]
async fn clearing_the_host_of_a_stored_manual_proxy_is_refused_and_changes_nothing() {
    let fixture = start(Layers::default(), Arc::default()).await;
    let manual = SettingsPatch {
        proxy_mode: Some(ProxyMode::Manual),
        ..host_and_port()
    };
    fixture
        .engine
        .patch_settings(&manual)
        .await
        .expect("a manual proxy");
    let without_host = SettingsPatch {
        proxy_host: Some(None),
        ..SettingsPatch::default()
    };

    let reason = refusal(&fixture, without_host).await;

    assert!(
        reason.starts_with("proxy.mode is manual without proxy.manual.host"),
        "{reason}"
    );
    assert_eq!(used(&fixture).await, proxy_10_0_0_1());
}

/// The port is stored too: with the host alone, the proxy would be unusable
/// already, and the reset would take nothing into that state.
#[tokio::test(start_paused = true)]
async fn resetting_the_host_alone_under_a_policy_manual_mode_is_refused() {
    let fixture = start(manual_by_policy(), stored(host_and_port_stored()).await).await;

    let keys = vec!["proxy.manual.host".to_owned()];
    let reason = reset_refusal(&fixture, Some(keys)).await;

    assert!(
        reason.starts_with("proxy.mode is manual without proxy.manual.host"),
        "{reason}"
    );
    assert!(reason.contains(ORIGIN), "{reason}");
    assert_eq!(used(&fixture).await, proxy_10_0_0_1());
}

#[tokio::test(start_paused = true)]
async fn a_change_that_leaves_the_files_manual_mode_without_a_host_names_the_host() {
    let complete = json!({
        "proxy.mode": "manual",
        "proxy.manual.host": "10.0.0.1",
        "proxy.manual.port": 3128,
    });
    let fixture = start(file_of(complete), Arc::default()).await;
    let without_host = SettingsPatch {
        proxy_host: Some(None),
        ..SettingsPatch::default()
    };

    let refused = fixture.engine.patch_settings(&without_host).await;

    let Err(AppError::Proxy { field, reason }) = refused else {
        panic!("not refused for the proxy's host: {refused:?}");
    };
    assert_eq!(field, ProxyField::Host);
    assert!(reason.contains("config.toml"), "{reason}");
}

#[tokio::test(start_paused = true)]
async fn manual_mode_from_the_config_file_without_a_host_or_port_starts_and_warns_once() {
    let fixture = start(file_of(json!({ "proxy.mode": "manual" })), Arc::default()).await;
    let mut warnings = fixture.engine.warnings();

    let warning = warnings.try_recv().expect("the start warning");
    let socks5 = SettingsPatch {
        proxy_type: Some(ProxyKind::Socks5),
        ..SettingsPatch::default()
    };
    fixture.engine.patch_settings(&socks5).await.expect("accepted");

    assert_eq!(warning, StartWarning::ProxyNotSet.to_string());
    assert_eq!(
        warning,
        "A manual proxy is on without a host or port, so downloads that would use it can't connect."
    );
    assert_eq!(used(&fixture).await, ProxyUse::Unusable);
    assert!(matches!(warnings.try_recv(), Err(TryRecvError::Empty)));
}

#[tokio::test(start_paused = true)]
async fn manual_mode_from_the_config_file_with_a_host_and_no_port_starts_fails_closed_and_warns_once() {
    let values = json!({ "proxy.mode": "manual", "proxy.manual.host": "proxy.example" });
    let fixture = start(file_of(values), Arc::default()).await;
    let mut warnings = fixture.engine.warnings();

    let warning = warnings.try_recv().expect("the start warning");

    assert_eq!(warning, StartWarning::ProxyNotSet.to_string());
    assert_eq!(used(&fixture).await, ProxyUse::Unusable);
    assert!(matches!(warnings.try_recv(), Err(TryRecvError::Empty)));
}

#[tokio::test(start_paused = true)]
async fn a_manual_proxy_with_a_host_and_port_starts_without_a_warning() {
    let fixture = start(manual_by_policy(), stored(host_and_port_stored()).await).await;
    let mut warnings = fixture.engine.warnings();

    assert_eq!(used(&fixture).await, proxy_10_0_0_1());
    assert!(matches!(warnings.try_recv(), Err(TryRecvError::Empty)));
}
