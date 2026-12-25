//! Downloads through a manual proxy (F-2.5): through an HTTP or HTTPS
//! proxy a plain-http target's requests go in absolute form and an
//! `https` target's through a `CONNECT` tunnel, its TLS checked against
//! its own name; SOCKS5 tunnels with and without remote DNS; bypassed and
//! loopback hosts go direct, loopback names to loopback without a lookup,
//! and a name that resolves only to an unspecified address is not reached.

use std::net::SocketAddr;
use std::time::Duration;

use bw_core::job::JobErrorKind;
use bw_core::ports::FailureDetail;
use bw_core::proxy::{Bypass, ProxyKind, ProxySettings, ProxyUse};
use bw_core::request::RequestOptions;
use bw_testkit::server::{Asked, Handshake, ProxyAnswer, ProxyProtocol};
use url::Host;

use crate::support::proxies::{MIXED_NAME, PUBLIC, Serving, Setup, TARGET, Through, UNSPECIFIED_NAME};
use crate::support::{BODY, PATH};

fn connected(through: &Through) -> Asked {
    Asked::Connect(format!("{TARGET}:{}", through.target().port().expect("port")))
}

fn shaken(server_name: &str, alpn: Option<&str>) -> Handshake {
    Handshake {
        server_name: Some(server_name.to_owned()),
        alpn: alpn.map(str::to_owned),
    }
}

async fn serving_https(protocol: ProxyProtocol) -> Through {
    Through::with(Setup {
        serving: Serving::Https,
        ..Setup::new(protocol, ProxyAnswer::Tunnel)
    })
    .await
}

#[tokio::test]
async fn a_plain_http_download_goes_to_an_http_proxy_in_absolute_form() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;

    let body = through
        .download(through.target(), through.manual(ProxyKind::Http))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert_eq!(
        through.proxy.asked(),
        [Asked::Absolute(through.target().to_string())]
    );
    assert!(
        through.lookups.asked().is_empty(),
        "{:?}",
        through.lookups.asked()
    );
}

#[tokio::test]
async fn a_plain_http_download_through_an_https_proxy_goes_in_absolute_form() {
    let through = Through::start(ProxyProtocol::Https, ProxyAnswer::Tunnel).await;

    let body = through
        .download(through.target(), through.manual(ProxyKind::Https))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert_eq!(
        through.proxy.asked(),
        [Asked::Absolute(through.target().to_string())]
    );
}

#[tokio::test]
async fn an_https_download_goes_through_a_connect_tunnel_under_its_own_name() {
    let through = serving_https(ProxyProtocol::Http).await;

    let body = through
        .download(through.target(), through.manual(ProxyKind::Http))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert_eq!(through.proxy.asked(), [connected(&through)]);
    assert_eq!(through.server.handshakes(), [shaken(TARGET, Some("h2"))]);
    assert!(
        through.lookups.asked().is_empty(),
        "{:?}",
        through.lookups.asked()
    );
}

#[tokio::test]
async fn an_https_download_through_an_https_proxy_is_tls_within_tls() {
    let through = serving_https(ProxyProtocol::Https).await;
    let mut proxy = through.manual(ProxyKind::Https);
    if let ProxyUse::Manual(manual) = &mut proxy.using {
        manual.host = Host::Domain("localhost".to_owned());
    }

    let body = through.download(through.target(), proxy).await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert_eq!(through.proxy.asked(), [connected(&through)]);
    assert_eq!(through.proxy.handshakes(), [shaken("localhost", None)]);
    assert_eq!(through.server.handshakes(), [shaken(TARGET, Some("h2"))]);
}

#[tokio::test]
async fn an_https_download_goes_through_socks5_under_its_own_name() {
    let through = serving_https(ProxyProtocol::Socks5).await;

    let body = through
        .download(through.target(), through.manual(ProxyKind::Socks5))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    let port = through.target().port().expect("port");
    assert_eq!(through.proxy.asked(), [Asked::SocksName(TARGET.to_owned(), port)]);
    assert_eq!(through.server.handshakes(), [shaken(TARGET, Some("h2"))]);
}

#[tokio::test]
async fn with_remote_dns_socks5_sends_the_name_and_nothing_is_looked_up() {
    let through = Through::start(ProxyProtocol::Socks5, ProxyAnswer::Tunnel).await;

    let body = through
        .download(through.target(), through.manual(ProxyKind::Socks5))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    let port = through.target().port().expect("port");
    assert_eq!(through.proxy.asked(), [Asked::SocksName(TARGET.to_owned(), port)]);
    assert!(
        through.lookups.asked().is_empty(),
        "{:?}",
        through.lookups.asked()
    );
}

/// The SOCKS5 proxy, with names looked up here.
fn without_remote_dns(through: &Through) -> ProxySettings {
    let mut proxy = through.manual(ProxyKind::Socks5);
    if let ProxyUse::Manual(manual) = &mut proxy.using {
        manual.remote_dns = false;
    }
    proxy
}

#[tokio::test]
async fn without_remote_dns_socks5_is_sent_the_address_looked_up_here() {
    let through = Through::start(ProxyProtocol::Socks5, ProxyAnswer::Tunnel).await;

    let body = through
        .download(through.target(), without_remote_dns(&through))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    let port = through.target().port().expect("port");
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    assert_eq!(through.proxy.asked(), [Asked::SocksAddress(address)]);
    assert_eq!(through.lookups.asked(), [TARGET]);
}

#[tokio::test]
async fn without_remote_dns_socks5_is_never_sent_an_unspecified_address() {
    let through = Through::start(ProxyProtocol::Socks5, ProxyAnswer::Tunnel).await;
    let port = through.target().port().expect("port");

    let mixed = through.target_as(MIXED_NAME);
    let mixed = through.download(mixed, without_remote_dns(&through)).await;
    let unspecified = through.target_as(UNSPECIFIED_NAME);
    let unspecified = through.download(unspecified, without_remote_dns(&through)).await;

    assert_eq!(mixed.expect("the download completes"), BODY);
    let failure = unspecified.expect_err("no address is left to send");
    assert_eq!(failure.detail, Some(FailureDetail::UnresolvedHost));
    let expected = format!("{UNSPECIFIED_NAME} resolved only to an unspecified address");
    assert!(failure.message.contains(&expected), "{}", failure.message);
    let public = SocketAddr::from((PUBLIC, port));
    assert_eq!(through.proxy.asked(), [Asked::SocksAddress(public)]);
}

#[tokio::test]
async fn a_bypassed_host_goes_direct() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let proxy = ProxySettings {
        bypass: Bypass::parse([".example"]).expect("valid entry"),
        ..through.manual(ProxyKind::Http)
    };

    let body = through.download(through.target(), proxy).await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
    assert_eq!(through.lookups.asked(), [TARGET]);
}

#[tokio::test]
async fn a_direct_name_that_resolves_only_to_an_unspecified_address_does_not_resolve() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let proxy = ProxySettings {
        bypass: Bypass::parse([".example"]).expect("valid entry"),
        ..through.manual(ProxyKind::Http)
    };

    let body = through.download(through.target_as(UNSPECIFIED_NAME), proxy).await;

    let failure = body.expect_err("no address is left to connect to");
    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.detail, Some(FailureDetail::UnresolvedHost));
    let expected = format!("{UNSPECIFIED_NAME} resolved only to an unspecified address");
    assert!(failure.message.contains(&expected), "{}", failure.message);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
}

#[tokio::test]
async fn a_loopback_host_goes_direct() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;

    let body = through
        .download(through.server.url(PATH), through.manual(ProxyKind::Http))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
}

#[tokio::test]
async fn a_loopback_name_goes_to_loopback_without_a_lookup() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let options = RequestOptions {
        proxy: through.manual(ProxyKind::Http),
        // Bounds the wait should a lookup send the request to its answer.
        read_timeout: Some(Duration::from_secs(5)),
        ..RequestOptions::default()
    };

    let named = through
        .download_with(through.target_as("localhost"), options.clone())
        .await;
    let under = through
        .download_with(through.target_as("app.localhost"), options)
        .await;

    assert_eq!(named.expect("localhost is reached"), BODY);
    assert_eq!(under.expect("app.localhost is reached"), BODY);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
    assert!(
        through.lookups.asked().is_empty(),
        "{:?}",
        through.lookups.asked()
    );
}

#[tokio::test]
async fn a_proxy_named_under_localhost_is_reached_without_a_lookup() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let mut proxy = through.manual(ProxyKind::Http);
    if let ProxyUse::Manual(manual) = &mut proxy.using {
        manual.host = Host::Domain("proxy.localhost".to_owned());
    }
    let options = RequestOptions {
        proxy,
        // Bounds the wait should a lookup send the request to its answer.
        read_timeout: Some(Duration::from_secs(5)),
        ..RequestOptions::default()
    };

    let body = through.download_with(through.target(), options).await;

    assert_eq!(body.expect("the proxy is reached"), BODY);
    assert_eq!(
        through.proxy.asked(),
        [Asked::Absolute(through.target().to_string())]
    );
    assert!(
        through.lookups.asked().is_empty(),
        "{:?}",
        through.lookups.asked()
    );
}
