//! Manual mode without a host or port (ARCHITECTURE §12.4): every request
//! fails as `network` / `proxy_unreachable` without connecting or looking
//! anything up, whatever its target: a named one, a bypassed one, or
//! loopback.

use bw_core::job::JobErrorKind;
use bw_core::ports::FailureDetail;
use bw_core::proxy::{Bypass, ProxySettings, ProxyUse};
use bw_testkit::server::{ProxyAnswer, ProxyProtocol};

use crate::support::proxies::{TARGET, Through};

fn unusable() -> ProxySettings {
    ProxySettings {
        using: ProxyUse::Unusable,
        bypass: Bypass::parse([TARGET]).expect("a bypass entry"),
    }
}

#[tokio::test]
async fn every_request_fails_as_proxy_unreachable_and_none_connects() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let targets = [
        through.target_as("named.example"),
        through.target(),
        through.target_as("localhost"),
        through.target_as("127.0.0.1"),
    ];

    for target in targets {
        let failure = through
            .download(target.clone(), unusable())
            .await
            .expect_err("no request is made");

        assert_eq!(failure.kind, JobErrorKind::Network, "{target}");
        assert_eq!(failure.detail, Some(FailureDetail::ProxyUnreachable), "{target}");
    }
    assert_eq!(through.server.connections().accepted, 0);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
    assert!(
        through.lookups.asked().is_empty(),
        "{:?}",
        through.lookups.asked()
    );
}
