//! Tunnels through a manual proxy (F-2.5) to targets named by an IPv6
//! address, a SOCKS5 reply that names the address it bound, and
//! `tls.insecure_hosts` matched on the target, never the proxy; a request
//! in absolute form, which never names a user name or password; and a
//! redirect to an unspecified address, which never reaches the proxy.

use std::net::{Ipv6Addr, SocketAddr};

use bw_core::insecure_hosts::InsecureHosts;
use bw_core::job::JobErrorKind;
use bw_core::ports::{FailureDetail, Retry};
use bw_core::proxy::ProxyKind;
use bw_core::request::RequestOptions;
use bw_testkit::server::{Asked, ProxyAnswer, ProxyProtocol, Redirect};

use crate::support::BODY;
use crate::support::proxies::{Serving, Setup, TARGET, Through};

const ADDRESS: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1);

fn insecure(through: &Through, hosts: &[&str]) -> RequestOptions {
    RequestOptions {
        proxy: through.manual(ProxyKind::Http),
        insecure_hosts: InsecureHosts::parse(hosts.iter().copied()).expect("valid hosts"),
        ..RequestOptions::default()
    }
}

#[tokio::test]
async fn an_ipv6_target_is_named_in_brackets_to_connect() {
    let through = Through::with(Setup {
        serving: Serving::SelfSigned,
        ..Setup::new(ProxyProtocol::Http, ProxyAnswer::Tunnel)
    })
    .await;
    let url = through.target_as("[2001:db8::1]");

    let body = through
        .download_with(url.clone(), insecure(&through, &["[2001:db8::1]"]))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    let port = url.port().expect("port");
    assert_eq!(
        through.proxy.asked(),
        [Asked::Connect(format!("[2001:db8::1]:{port}"))]
    );
}

#[tokio::test]
async fn an_ipv6_target_is_sent_to_socks5_as_an_ipv6_address() {
    let through = Through::start(ProxyProtocol::Socks5, ProxyAnswer::Tunnel).await;
    let url = through.target_as("[2001:db8::1]");

    let body = through
        .download(url.clone(), through.manual(ProxyKind::Socks5))
        .await;

    assert_eq!(body.expect("the download completes"), BODY);
    let address = SocketAddr::from((ADDRESS, url.port().expect("port")));
    assert_eq!(through.proxy.asked(), [Asked::SocksAddress(address)]);
}

#[tokio::test]
async fn a_socks5_reply_that_names_its_bound_address_opens_the_tunnel() {
    let through = Through::start(ProxyProtocol::Socks5, ProxyAnswer::BoundName).await;

    let body = through
        .download(through.target(), through.manual(ProxyKind::Socks5))
        .await;

    assert_eq!(body.expect("the bytes after the reply are the target's"), BODY);
}

#[tokio::test]
async fn insecure_hosts_are_matched_on_the_target_not_the_proxy() {
    let through = Through::with(Setup {
        serving: Serving::SelfSigned,
        ..Setup::new(ProxyProtocol::Http, ProxyAnswer::Tunnel)
    })
    .await;

    let listed = through
        .download_with(through.target(), insecure(&through, &[TARGET]))
        .await;
    let proxy_listed = through
        .download_with(through.target(), insecure(&through, &["127.0.0.1"]))
        .await;

    assert_eq!(listed.expect("the target is listed"), BODY);
    let failure = proxy_listed.expect_err("only the proxy is listed");
    assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
    assert_eq!(failure.retry, Retry::Fatal);
    assert_ne!(failure.detail, Some(FailureDetail::Proxy), "{}", failure.message);
    assert!(
        failure.message.starts_with(&format!("TLS with {TARGET} failed")),
        "{}",
        failure.message
    );
}

#[tokio::test]
async fn a_request_in_absolute_form_never_holds_a_login() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let port = through.target().port().expect("port");
    let path = through.target().path().to_owned();
    let signed = format!("http://ann:secret@elsewhere.example:{port}{path}");
    through.server.redirect("/moved", Redirect::new(302, signed));
    let moved = through.target().join("/moved").expect("URL");

    let body = through
        .download(moved.clone(), through.manual(ProxyKind::Http))
        .await;

    assert_eq!(body.expect("the redirect is followed"), BODY);
    let bare = format!("http://elsewhere.example:{port}{path}");
    assert_eq!(
        through.proxy.asked(),
        [Asked::Absolute(moved.to_string()), Asked::Absolute(bare)]
    );
}

#[tokio::test]
async fn a_redirect_to_an_unspecified_address_never_reaches_the_proxy() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let port = through.target().port().expect("port");
    let path = through.target().path().to_owned();
    through
        .server
        .redirect("/moved", Redirect::new(302, format!("http://[::]:{port}{path}")));
    let moved = through.target().join("/moved").expect("URL");

    let body = through
        .download(moved.clone(), through.manual(ProxyKind::Http))
        .await;

    let failure = body.expect_err("the redirect is refused");
    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.retry, Retry::Fatal);
    assert!(
        failure.message.contains("is an unspecified address"),
        "{}",
        failure.message
    );
    assert_eq!(through.proxy.asked(), [Asked::Absolute(moved.to_string())]);
}
