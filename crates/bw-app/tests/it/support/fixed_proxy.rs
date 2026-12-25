//! An engine whose proxy keys come from layers no write changes, and the
//! proxy its downloads carry (ARCHITECTURE §12.4).

use std::net::Ipv4Addr;
use std::sync::Arc;

use bw_app::{AddJob, AppError, Layers};
use bw_core::api::settings::SettingsPatch;
use bw_core::locator::Locator;
use bw_core::ports::{ManagedPolicy, StatePort, StateWrite};
use bw_core::proxy::{ManualProxy, ProxyKind, ProxyUse};
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};
use url::Host;

use super::{Fixture, GatedProtocol, Setup, URL};

pub const ORIGIN: &str = "/etc/bitwire/policy.toml";

pub fn policy_of(values: Value) -> Layers {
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

pub fn manual_by_policy() -> Layers {
    policy_of(json!({ "proxy.mode": "manual" }))
}

pub async fn stored(values: Value) -> Arc<MemoryState> {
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

pub async fn start(layers: Layers, state: Arc<MemoryState>) -> Fixture {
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
pub async fn used(fixture: &Fixture) -> ProxyUse {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add");
    fixture.protocol.requested(1).await[0].proxy.using.clone()
}

pub fn proxy_10_0_0_1() -> ProxyUse {
    ProxyUse::Manual(ManualProxy {
        kind: ProxyKind::Http,
        host: Host::Ipv4(Ipv4Addr::new(10, 0, 0, 1)),
        port: 3128,
        remote_dns: true,
    })
}

pub fn host_and_port() -> SettingsPatch {
    SettingsPatch {
        proxy_host: Some(Some("10.0.0.1".to_owned())),
        proxy_port: Some(Some(3128)),
        ..SettingsPatch::default()
    }
}

pub async fn refusal(fixture: &Fixture, patch: SettingsPatch) -> String {
    match fixture.engine.patch_settings(&patch).await {
        Err(AppError::Proxy { reason, .. }) => reason,
        other => panic!("not refused for the proxy: {other:?}"),
    }
}
