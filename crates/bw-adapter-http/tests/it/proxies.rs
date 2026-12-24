//! Downloads through a manual proxy (F-2.5): HTTP `CONNECT` over TCP and
//! over TLS, and SOCKS5 with and without remote DNS; bypassed and
//! loopback hosts go direct, and a changed setting never reuses a
//! connection made under the old one.

use std::net::SocketAddr;

use bw_core::proxy::{Bypass, ProxyKind, ProxySettings, ProxyUse};
use bw_testkit::server::{Asked, ProxyAnswer, ProxyProtocol};

use crate::support::proxies::{TARGET, Through};
use crate::support::{BODY, PATH};

fn connected(through: &Through) -> Asked {
    Asked::Connect(format!("{TARGET}:{}", through.target().port().expect("port")))
}

#[tokio::test]
async fn a_download_goes_through_an_http_proxy_that_looks_the_name_up() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;

    let body = through
        .download(through.target(), through.manual(ProxyKind::Http))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert_eq!(through.proxy.asked(), [connected(&through)]);
    assert!(
        through.lookups.asked().is_empty(),
        "{:?}",
        through.lookups.asked()
    );
}

#[tokio::test]
async fn a_download_goes_through_an_https_proxy() {
    let through = Through::start(ProxyProtocol::Https, ProxyAnswer::Tunnel).await;

    let body = through
        .download(through.target(), through.manual(ProxyKind::Https))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert_eq!(through.proxy.asked(), [connected(&through)]);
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

#[tokio::test]
async fn without_remote_dns_socks5_is_sent_the_address_looked_up_here() {
    let through = Through::start(ProxyProtocol::Socks5, ProxyAnswer::Tunnel).await;
    let mut proxy = through.manual(ProxyKind::Socks5);
    if let ProxyUse::Manual(manual) = &mut proxy.using {
        manual.remote_dns = false;
    }

    let body = through.download(through.target(), proxy).await;

    assert_eq!(body.expect("the download completes"), BODY);
    let port = through.target().port().expect("port");
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    assert_eq!(through.proxy.asked(), [Asked::SocksAddress(address)]);
    assert_eq!(through.lookups.asked(), [TARGET]);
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
async fn a_loopback_host_goes_direct() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;

    let body = through
        .download(through.server.url(PATH), through.manual(ProxyKind::Http))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
}

#[tokio::test]
async fn a_changed_setting_makes_new_connections_and_reuses_none() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let direct = ProxySettings {
        using: ProxyUse::None,
        ..ProxySettings::default()
    };

    through
        .download(through.target(), direct.clone())
        .await
        .expect("direct");
    through
        .download(through.target(), through.manual(ProxyKind::Http))
        .await
        .expect("proxied");
    through
        .download(through.target(), direct)
        .await
        .expect("direct again");

    assert_eq!(through.proxy.asked(), [connected(&through)]);
    let connections = through
        .server
        .requests()
        .iter()
        .map(|request| request.connection)
        .collect::<Vec<_>>();
    assert_eq!(connections, [1, 2, 3]);
}
