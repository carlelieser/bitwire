//! The `proxy.*` keys (F-2.5): their defaults and refusals, manual mode
//! taking effect only with a host and port, and every request taking the
//! proxy in effect when it is made, a running download's next one,
//! a probe, and a published checksum's lookup included.

use std::net::Ipv4Addr;
use std::time::Duration;

use crate::support::{self, BLOCK, Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, AppError, ConfigFile, Layers, Settings};
use bw_core::api::settings::{SettingLayer, SettingsPatch};
use bw_core::locator::Locator;
use bw_core::proxy::{ManualProxy, ProxyKind, ProxyMode, ProxyUse};
use bw_core::request::{RequestContext, RequestOptions};
use serde_json::json;
use url::Host;

fn manual() -> SettingsPatch {
    SettingsPatch {
        proxy_mode: Some(ProxyMode::Manual),
        proxy_type: Some(ProxyKind::Socks5),
        proxy_host: Some(Some("10.0.0.1".to_owned())),
        proxy_port: Some(Some(1080)),
        ..SettingsPatch::default()
    }
}

fn used(requests: &[RequestOptions]) -> Vec<ProxyUse> {
    requests
        .iter()
        .map(|options| options.proxy.using.clone())
        .collect()
}

async fn add(fixture: &Fixture) {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add");
}

async fn refusal(fixture: &Fixture, patch: SettingsPatch) -> String {
    let refused = fixture.engine.patch_settings(&patch).await.expect_err("refused");
    match refused {
        AppError::InvalidInput(reason) | AppError::Proxy { reason, .. } => reason,
        AppError::Setting(refusal) => format!("{} {:?}", refusal.key, refusal.allowed),
        other => panic!("refused for another reason: {other}"),
    }
}

#[tokio::test(start_paused = true)]
async fn the_proxy_follows_the_system_by_default_with_remote_dns_on() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let view = fixture.engine.settings();

    assert_eq!(view.proxy_mode, ProxyMode::System);
    assert_eq!(view.proxy_type, ProxyKind::Http);
    assert_eq!(
        (view.proxy_host, view.proxy_port, view.proxy_sign_in.user),
        (None, None, None)
    );
    assert!(view.proxy_remote_dns);
    assert!(view.proxy_bypass.is_empty());
    assert_eq!(view.sources["proxy.mode"].layer, SettingLayer::Default);
}

#[tokio::test(start_paused = true)]
async fn a_manual_proxy_reaches_every_request() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let bypass = SettingsPatch {
        proxy_bypass: Some(vec!["*.Internal.example".to_owned(), "10.0.0.0/8".to_owned()]),
        ..manual()
    };

    let view = fixture.engine.patch_settings(&bypass).await.expect("patch");
    add(&fixture).await;
    let requests = fixture.protocol.requested(2).await;

    assert_eq!(view.proxy_host.as_deref(), Some("10.0.0.1"));
    assert_eq!(view.proxy_bypass, ["*.internal.example", "10.0.0.0/8"]);
    assert_eq!(used(&requests), [manual_proxy(), manual_proxy()]);
}

/// The proxy [`manual`] sets, as a request carries it.
fn manual_proxy() -> ProxyUse {
    ProxyUse::Manual(ManualProxy {
        kind: ProxyKind::Socks5,
        host: Host::Ipv4(Ipv4Addr::new(10, 0, 0, 1)),
        port: 1080,
        remote_dns: true,
    })
}

#[tokio::test(start_paused = true)]
async fn a_probe_goes_through_the_manual_proxy() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture.engine.patch_settings(&manual()).await.expect("patch");

    let input = Locator::parse(URL).expect("URL");
    fixture
        .engine
        .probe(input, RequestContext::default())
        .await
        .expect("probe");
    let requests = fixture.protocol.requested(1).await;

    assert_eq!(used(&requests), [manual_proxy()]);
}

#[tokio::test(start_paused = true)]
async fn a_published_checksum_is_looked_for_through_the_manual_proxy() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let discovering = SettingsPatch {
        sidecar_discovery: Some(true),
        ..manual()
    };
    fixture.engine.patch_settings(&discovering).await.expect("patch");

    let input = Locator::parse(URL).expect("URL");
    fixture.engine.published_checksum(&input).await;
    let requests = fixture.protocol.requested(1).await;

    assert_eq!(used(&requests[..1]), [manual_proxy()]);
}

#[tokio::test(start_paused = true)]
async fn manual_mode_without_a_host_and_port_is_refused_and_changes_nothing() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let without_port = SettingsPatch {
        proxy_port: None,
        ..manual()
    };
    let without_host = SettingsPatch {
        proxy_host: None,
        ..manual()
    };

    let refusals = [
        refusal(&fixture, without_port).await,
        refusal(&fixture, without_host).await,
    ];

    assert!(
        refusals[0].starts_with("proxy.mode is manual without proxy.manual.port"),
        "{}",
        refusals[0]
    );
    assert!(
        refusals[1].starts_with("proxy.mode is manual without proxy.manual.host"),
        "{}",
        refusals[1]
    );
    assert_eq!(fixture.engine.settings().proxy_mode, ProxyMode::System);
}

#[tokio::test(start_paused = true)]
async fn manual_mode_from_the_config_file_without_a_port_refuses_the_start() {
    let serde_json::Value::Object(values) = json!({
        "proxy.mode": "manual",
        "proxy.manual.host": "proxy.example",
    }) else {
        unreachable!("an object");
    };
    let layers = Layers {
        file: Some(ConfigFile {
            path: support::folder().join("config.toml"),
            values,
            ..ConfigFile::default()
        }),
        ..Layers::default()
    };
    let setup = Setup {
        layers,
        ..Setup::default()
    };

    let refused = Fixture::try_start_with(setup, GatedProtocol::open()).await;

    let Err(AppError::InvalidConfigFile(refusal)) = refused else {
        panic!("not refused as the file's");
    };
    let message = refusal.to_string();
    assert!(
        message.contains("proxy.mode is manual without proxy.manual.port (proxy.mode from config.toml"),
        "{message}"
    );
}

/// A bad host, port 0, a blocked port, a long user, a bad bypass entry,
/// and a bypass list past its bound.
fn bad_values() -> [SettingsPatch; 6] {
    [
        SettingsPatch {
            proxy_host: Some(Some("proxy.example.com:8080".to_owned())),
            ..SettingsPatch::default()
        },
        SettingsPatch {
            proxy_port: Some(Some(0)),
            ..SettingsPatch::default()
        },
        SettingsPatch {
            proxy_port: Some(Some(25)),
            ..SettingsPatch::default()
        },
        SettingsPatch {
            proxy_user: Some(Some("u".repeat(257))),
            ..SettingsPatch::default()
        },
        SettingsPatch {
            proxy_bypass: Some(vec!["files.example".to_owned(), "example.com:443".to_owned()]),
            ..SettingsPatch::default()
        },
        SettingsPatch {
            proxy_bypass: Some((0..257).map(|index| format!("h{index}.example")).collect()),
            ..SettingsPatch::default()
        },
    ]
}

#[tokio::test(start_paused = true)]
async fn a_bad_host_port_user_or_bypass_is_refused() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let mut reasons = Vec::new();
    for case in bad_values() {
        reasons.push(refusal(&fixture, case).await);
    }

    assert!(
        reasons[0].starts_with("proxy.manual.host is not a host name or IP address"),
        "{}",
        reasons[0]
    );
    assert!(reasons[1].starts_with("proxy.manual.port"), "{}", reasons[1]);
    assert_eq!(reasons[2], "proxy.manual.port is on the blocked-port list");
    assert_eq!(reasons[3], "proxy.manual.user may hold at most 256 bytes");
    assert!(
        reasons[4].starts_with("proxy.bypass entry 2 is not a host"),
        "{}",
        reasons[4]
    );
    assert_eq!(reasons[5], "proxy.bypass has more than 256 entries");
}

/// Two connections that split down to single blocks, the second slow, so
/// the first finishes and takes half of the second's range: a new request
/// of the same running transfer.
fn splitting_around_a_slow_connection() -> (Setup, GatedProtocol) {
    let setup = Setup {
        settings: Settings {
            connections_per_job: 2,
            min_segment: BLOCK,
            ..support::settings()
        },
        ..Setup::default()
    };
    let protocol = GatedProtocol::held().slowing_first_at(2 * BLOCK, Duration::from_millis(100));
    (setup, protocol)
}

#[tokio::test(start_paused = true)]
async fn a_running_download_takes_a_changed_proxy_on_its_next_connection() {
    let (setup, protocol) = splitting_around_a_slow_connection();
    let fixture = Fixture::start_with(setup, protocol).await;
    add(&fixture).await;
    let first = fixture.protocol.requested(3).await;
    let none = SettingsPatch {
        proxy_mode: Some(ProxyMode::None),
        ..SettingsPatch::default()
    };

    fixture.engine.patch_settings(&none).await.expect("patch");
    fixture.protocol.release();
    let later = fixture.protocol.requested(4).await;

    assert_eq!(
        used(&first),
        [ProxyUse::System, ProxyUse::System, ProxyUse::System]
    );
    let opens = fixture.protocol.opens();
    assert!(
        opens[2].start > 2 * BLOCK && opens[2].end == 4 * BLOCK,
        "{opens:?}: half of the slow range"
    );
    assert_eq!(used(&later[3..4]), [ProxyUse::None]);
}
