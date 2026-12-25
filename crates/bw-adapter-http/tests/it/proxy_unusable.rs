//! Manual mode without a host or port (ARCHITECTURE §12.4): a request
//! that would go through the proxy fails as `network` / `proxy_not_set`,
//! to be retried, without connecting or looking anything up; this machine
//! and bypassed targets connect directly, as under a complete proxy.

use bw_core::job::JobErrorKind;
use bw_core::ports::{FailureDetail, Retry};
use bw_core::proxy::{Bypass, ProxySettings, ProxyUse};
use bw_testkit::server::{ProxyAnswer, ProxyProtocol};

use crate::support::BODY;
use crate::support::proxies::{TARGET, Through};

fn unusable(bypass: &[&str]) -> ProxySettings {
    ProxySettings {
        using: ProxyUse::Unusable,
        bypass: Bypass::parse(bypass.iter().copied()).expect("bypass entries"),
    }
}

async fn through() -> Through {
    Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await
}

#[tokio::test]
async fn a_request_that_would_use_the_proxy_fails_as_proxy_not_set_and_none_connects() {
    let through = through().await;

    let failure = through
        .download(through.target(), unusable(&[]))
        .await
        .expect_err("no request is made");

    assert_eq!(failure.kind, JobErrorKind::Network, "{}", failure.message);
    assert_eq!(failure.retry, Retry::Transient);
    assert_eq!(failure.detail, Some(FailureDetail::ProxyNotSet));
    assert_eq!(through.server.connections().accepted, 0);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
    assert!(
        through.lookups.asked().is_empty(),
        "{:?}",
        through.lookups.asked()
    );
}

#[tokio::test]
async fn a_bypassed_target_connects_directly() {
    let through = through().await;

    let body = through
        .download(through.target(), unusable(&[TARGET]))
        .await
        .expect("a direct download");

    assert_eq!(body, BODY);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
}

#[tokio::test]
async fn this_machine_connects_directly() {
    for host in ["127.0.0.1", "localhost"] {
        let through = through().await;

        let body = through
            .download(through.target_as(host), unusable(&[]))
            .await
            .expect("a direct download");

        assert_eq!(body, BODY, "{host}");
        assert!(through.proxy.asked().is_empty(), "{host}");
    }
}
