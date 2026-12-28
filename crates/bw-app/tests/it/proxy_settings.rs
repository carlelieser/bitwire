use std::net::Ipv4Addr;
use std::time::Duration;

use crate::support::{self, BLOCK, Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, AppError, Settings};
use bw_core::api::settings::{SettingLayer, SettingsPatch};
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
use bw_core::proxy::{ManualProxy, ProxyKind, ProxyMode, ProxyUse};
use bw_core::request::{RequestContext, RequestOptions};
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

    assert_eq!(view.proxy.mode, ProxyMode::System);
    assert_eq!(view.proxy.kind, ProxyKind::Http);
    assert_eq!(
        (view.proxy.host, view.proxy.port, view.proxy.user),
        (None, None, None)
    );
    assert!(view.proxy.remote_dns);
    assert!(view.proxy.bypass.is_empty());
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

    assert_eq!(view.proxy.host.as_deref(), Some("10.0.0.1"));
    assert_eq!(view.proxy.bypass, ["*.internal.example", "10.0.0.0/8"]);
    assert_eq!(used(&requests), [manual_proxy(), manual_proxy()]);
}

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
    assert_eq!(fixture.engine.settings().proxy.mode, ProxyMode::System);
}

#[tokio::test(start_paused = true)]
async fn a_non_canonical_ipv4_proxy_host_is_stored_in_canonical_form() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    for (given, expected) in [("01.2.3.4", "1.2.3.4"), ("0x1", "0.0.0.1"), ("1.2.3", "1.2.0.3")] {
        let patch = SettingsPatch {
            proxy_host: Some(Some(given.to_owned())),
            ..SettingsPatch::default()
        };
        fixture.engine.patch_settings(&patch).await.expect("patch");

        assert_eq!(
            fixture
                .state
                .setting("proxy.manual.host")
                .await
                .expect("read")
                .as_deref(),
            Some(format!("\"{expected}\"").as_str()),
            "{given} stored as typed"
        );
        assert_eq!(
            fixture.engine.settings().proxy.host.as_deref(),
            Some(expected),
            "{given} shown as typed"
        );
    }
}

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

/// The first connection finishes and takes half of the slow one's range: a
/// new request of the same running transfer.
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
