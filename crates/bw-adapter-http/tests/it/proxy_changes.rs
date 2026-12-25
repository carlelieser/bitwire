//! A changed proxy setting (F-2.5): new requests make new connections
//! under it and reuse none made under the old one; a request already
//! sent finishes under the setting it started with, its redirect
//! included; and the old setting's pools go once no request holds them.

use bw_core::proxy::{ProxyKind, ProxySettings, ProxyUse};
use bw_core::request::RequestOptions;
use bw_testkit::server::{Asked, Fault, Gate, ProxyAnswer, ProxyProtocol, Redirect};

use crate::support::BODY;
use crate::support::proxies::{TARGET, Through, read_all};

fn direct() -> ProxySettings {
    ProxySettings {
        using: ProxyUse::None,
        ..ProxySettings::default()
    }
}

fn under(proxy: ProxySettings) -> RequestOptions {
    RequestOptions {
        proxy,
        ..RequestOptions::default()
    }
}

/// The proxy's record kills a kept pool in every order: a pool made under
/// the old setting would make its new connections direct, whether or not
/// the HTTP library hands back an idle one first.
#[tokio::test]
async fn a_changed_setting_makes_new_connections_and_reuses_none() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;

    through
        .download(through.target(), direct())
        .await
        .expect("direct");
    through
        .download(through.target(), through.manual(ProxyKind::Http))
        .await
        .expect("proxied");
    through
        .download(through.target(), direct())
        .await
        .expect("direct again");

    assert_eq!(
        through.proxy.asked(),
        [Asked::Absolute(through.target().to_string())]
    );
    let connections = through
        .server
        .requests()
        .iter()
        .map(|request| request.connection)
        .collect::<Vec<_>>();
    assert_eq!(connections, [1, 2, 3]);
}

#[tokio::test]
async fn the_old_settings_pools_go_once_their_last_download_ends() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;

    let old = through
        .open(through.target(), under(direct()))
        .await
        .expect("open under the old setting");
    let new = through
        .download(through.target(), through.manual(ProxyKind::Http))
        .await;
    let rest = read_all(old).await;

    assert_eq!(new.expect("the new setting's download"), BODY);
    assert_eq!(rest.expect("the old setting's download"), BODY);
    assert_eq!(through.http.live_pools(), 1);
}

#[tokio::test]
async fn a_redirect_is_followed_under_the_setting_its_request_started_with() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let port = through.target().port().expect("port");
    let elsewhere = format!("http://elsewhere.example:{port}{}", through.target().path());
    through
        .server
        .redirect("/moved", Redirect::new(302, elsewhere.clone()));
    let gate = Gate::new();
    through.server.inject("/moved", Fault::HeldHeaders(gate.clone()));
    let moved = through.target().join("/moved").expect("URL");

    let started = tokio::spawn({
        let http = through.http.clone();
        let request = through.request(moved.clone(), through.manual(ProxyKind::Http), None);
        async move {
            bw_core::ports::ProtocolPort::open(&http, request)
                .await
                .map(|_| ())
        }
    });
    gate.held().await;
    let changed = through.download(through.target(), direct()).await;
    gate.open();
    let followed = started.await.expect("the task ends");

    assert_eq!(changed.expect("a new request goes direct"), BODY);
    followed.expect("the redirect is followed through the proxy");
    let asked = [Asked::Absolute(moved.to_string()), Asked::Absolute(elsewhere)];
    assert_eq!(through.proxy.asked(), asked);
    assert_eq!(through.lookups.asked(), [TARGET]);
}
