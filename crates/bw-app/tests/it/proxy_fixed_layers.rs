//! Manual proxy mode without a host or port (ARCHITECTURE §12.4): set by
//! a layer no write changes, the engine starts and fails closed, every
//! request carrying the unusable proxy, never the system's and never none;
//! a write is refused for that rule only when it changes `proxy.mode`,
//! `proxy.manual.host` or `proxy.manual.port`.

use std::ffi::OsString;
use std::net::Ipv4Addr;
use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, AppError, Layers};
use bw_core::api::settings::SettingsPatch;
use bw_core::locator::Locator;
use bw_core::ports::{ManagedPolicy, StatePort, StateWrite};
use bw_core::proxy::{ManualProxy, ProxyKind, ProxyMode, ProxyUse};
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};
use url::Host;

const ORIGIN: &str = "/etc/bitwire/policy.toml";

fn policy_of(values: Value) -> Layers {
    let Value::Object(values) = values else {
        panic!("an object");
    };
    let policy = ManagedPolicy {
        origin: ORIGIN.to_owned(),
        values,
        ..ManagedPolicy::default()
    };
    Layers {
        policy: Some(policy),
        ..Layers::default()
    }
}

fn manual_by_policy() -> Layers {
    policy_of(json!({ "proxy.mode": "manual" }))
}

async fn stored(values: Value) -> Arc<MemoryState> {
    let state = Arc::new(MemoryState::default());
    let Value::Object(values) = values else {
        panic!("an object");
    };
    let writes = values
        .into_iter()
        .map(|(key, value)| StateWrite::PutSetting {
            key,
            value: value.to_string(),
        })
        .collect();
    state.commit(writes).await.expect("store");
    state
}

async fn start(layers: Layers, state: Arc<MemoryState>) -> Fixture {
    let setup = Setup {
        state,
        layers,
        ..Setup::default()
    };
    match Fixture::try_start_with(setup, GatedProtocol::open()).await {
        Ok(fixture) => fixture,
        Err(refused) => panic!("the engine refused to start: {refused}"),
    }
}

/// The proxy the first request of a new download carries.
async fn used(fixture: &Fixture) -> ProxyUse {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add");
    fixture.protocol.requested(1).await[0].proxy.using.clone()
}

fn proxy_10_0_0_1() -> ProxyUse {
    ProxyUse::Manual(ManualProxy {
        kind: ProxyKind::Http,
        host: Host::Ipv4(Ipv4Addr::new(10, 0, 0, 1)),
        port: 3128,
        remote_dns: true,
    })
}

fn host_and_port() -> SettingsPatch {
    SettingsPatch {
        proxy_host: Some(Some("10.0.0.1".to_owned())),
        proxy_port: Some(Some(3128)),
        ..SettingsPatch::default()
    }
}

async fn refusal(fixture: &Fixture, patch: SettingsPatch) -> String {
    match fixture.engine.patch_settings(&patch).await {
        Err(AppError::Proxy { reason, .. }) => reason,
        other => panic!("not refused for the proxy: {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_policy_manual_mode_without_a_host_or_port_fails_closed() {
    let fixture = start(manual_by_policy(), Arc::default()).await;

    assert_eq!(used(&fixture).await, ProxyUse::Unusable);
}

#[tokio::test(start_paused = true)]
async fn a_policy_manual_mode_with_a_stored_host_alone_fails_closed() {
    let state = stored(json!({ "proxy.manual.host": "10.0.0.1" })).await;
    let fixture = start(manual_by_policy(), state).await;

    assert_eq!(used(&fixture).await, ProxyUse::Unusable);
}

#[tokio::test(start_paused = true)]
async fn manual_mode_from_a_variable_or_a_flag_without_a_host_or_port_fails_closed() {
    let variable = Layers {
        environment: vec![("BITWIRE_PROXY_MODE".to_owned(), OsString::from("manual"))],
        ..Layers::default()
    };
    let flag = Layers {
        flags: vec![("proxy.mode".to_owned(), "manual".to_owned())],
        ..Layers::default()
    };

    for layers in [variable, flag] {
        let fixture = start(layers, Arc::default()).await;

        assert_eq!(used(&fixture).await, ProxyUse::Unusable);
    }
}

#[tokio::test(start_paused = true)]
async fn the_type_alone_is_accepted_under_a_policy_manual_mode_and_still_fails_closed() {
    let fixture = start(manual_by_policy(), Arc::default()).await;
    let socks5 = SettingsPatch {
        proxy_type: Some(ProxyKind::Socks5),
        ..SettingsPatch::default()
    };

    let view = fixture.engine.patch_settings(&socks5).await.expect("accepted");

    assert_eq!(view.proxy.kind, ProxyKind::Socks5);
    assert_eq!(used(&fixture).await, ProxyUse::Unusable);
}

#[tokio::test(start_paused = true)]
async fn remote_dns_alone_is_accepted_under_a_policy_manual_mode_and_still_fails_closed() {
    let fixture = start(manual_by_policy(), Arc::default()).await;
    let local_lookups = SettingsPatch {
        proxy_remote_dns: Some(false),
        ..SettingsPatch::default()
    };

    let view = fixture
        .engine
        .patch_settings(&local_lookups)
        .await
        .expect("accepted");

    assert!(!view.proxy.remote_dns);
    assert_eq!(used(&fixture).await, ProxyUse::Unusable);
}

#[tokio::test(start_paused = true)]
async fn a_host_and_port_patched_under_a_policy_manual_mode_take_effect() {
    let fixture = start(manual_by_policy(), Arc::default()).await;

    fixture
        .engine
        .patch_settings(&host_and_port())
        .await
        .expect("accepted");

    assert_eq!(used(&fixture).await, proxy_10_0_0_1());
}

#[tokio::test(start_paused = true)]
async fn the_port_alone_is_refused_under_a_policy_manual_mode() {
    let fixture = start(manual_by_policy(), Arc::default()).await;
    let port = SettingsPatch {
        proxy_port: Some(Some(3128)),
        ..SettingsPatch::default()
    };

    let reason = refusal(&fixture, port).await;

    assert!(
        reason.starts_with("proxy.mode is manual without proxy.manual.host"),
        "{reason}"
    );
    assert!(reason.contains(ORIGIN), "{reason}");
    assert_eq!(fixture.engine.settings().proxy.port, None);
}

#[tokio::test(start_paused = true)]
async fn manual_mode_alone_is_refused_and_changes_nothing() {
    let fixture = start(Layers::default(), Arc::default()).await;
    let manual = SettingsPatch {
        proxy_mode: Some(ProxyMode::Manual),
        ..SettingsPatch::default()
    };

    let reason = refusal(&fixture, manual).await;

    assert!(
        reason.starts_with("proxy.mode is manual without proxy.manual.host"),
        "{reason}"
    );
    assert_eq!(fixture.engine.settings().proxy.mode, ProxyMode::System);
}

#[tokio::test(start_paused = true)]
async fn removing_the_port_of_a_manual_proxy_is_refused_and_changes_nothing() {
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
    let without_port = SettingsPatch {
        proxy_port: Some(None),
        ..SettingsPatch::default()
    };

    let reason = refusal(&fixture, without_port).await;

    assert!(
        reason.starts_with("proxy.mode is manual without proxy.manual.port"),
        "{reason}"
    );
    assert_eq!(fixture.engine.settings().proxy.port, Some(3128));
}

#[tokio::test(start_paused = true)]
async fn a_policy_manual_mode_takes_a_stored_host_and_port() {
    let state = stored(json!({ "proxy.manual.host": "10.0.0.1", "proxy.manual.port": 3128 })).await;
    let fixture = start(manual_by_policy(), state).await;

    assert_eq!(used(&fixture).await, proxy_10_0_0_1());
}

#[tokio::test(start_paused = true)]
async fn system_mode_stays_the_system_proxy() {
    let fixture = start(policy_of(json!({ "proxy.mode": "system" })), Arc::default()).await;

    assert_eq!(used(&fixture).await, ProxyUse::System);
}

#[tokio::test(start_paused = true)]
async fn a_stored_manual_proxy_outlives_a_restart() {
    let state = Arc::new(MemoryState::default());
    let fixture = start(Layers::default(), Arc::clone(&state)).await;
    let manual = SettingsPatch {
        proxy_mode: Some(ProxyMode::Manual),
        ..host_and_port()
    };
    fixture
        .engine
        .patch_settings(&manual)
        .await
        .expect("a manual proxy");
    drop(fixture);

    let restarted = start(Layers::default(), state).await;

    assert_eq!(restarted.engine.settings().proxy.mode, ProxyMode::Manual);
    assert_eq!(used(&restarted).await, proxy_10_0_0_1());
}
