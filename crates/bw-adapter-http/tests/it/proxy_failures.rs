//! How a request fails on its proxy (F-2.5): one that can't be reached or
//! goes silent is `network` with `proxy_unreachable`; one that asks for a
//! sign-in is `auth_required`; one that won't connect, or answers past its
//! header's bound, is `network` without a detail.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, FailureDetail, ProtocolError, ProtocolPort, Retry};
use bw_core::proxy::{ProxyKind, ProxyUse};
use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use bw_testkit::server::{ProxyAnswer, ProxyProtocol};
use tokio::net::TcpListener;

use crate::support::proxies::Through;

async fn failing(protocol: ProxyProtocol, answer: ProxyAnswer, kind: ProxyKind) -> AdapterFailure {
    let through = Through::start(protocol, answer).await;
    let downloaded = through.download(through.target(), through.manual(kind)).await;
    downloaded.expect_err("the proxy fails the request")
}

#[tokio::test]
async fn a_proxy_that_refuses_connections_is_unreachable() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let closed = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let mut proxy = through.manual(ProxyKind::Http);
    if let ProxyUse::Manual(manual) = &mut proxy.using {
        manual.port = closed.local_addr().expect("address").port();
    }
    drop(closed);

    let failure = through
        .download(through.target(), proxy)
        .await
        .expect_err("refused");

    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.retry, Retry::Transient);
    assert_eq!(failure.detail, Some(FailureDetail::ProxyUnreachable));
}

#[tokio::test]
async fn a_proxy_that_asks_for_a_sign_in_fails_the_request() {
    let cases = [
        (ProxyProtocol::Http, ProxyAnswer::Status(407), ProxyKind::Http),
        (ProxyProtocol::Socks5, ProxyAnswer::NoMethod, ProxyKind::Socks5),
    ];
    for (protocol, answer, kind) in cases {
        let failure = failing(protocol, answer, kind).await;

        assert_eq!(failure.kind, JobErrorKind::AuthRequired, "{kind:?}");
        assert_eq!(failure.retry, Retry::Fatal, "{kind:?}");
        assert_eq!(failure.detail, Some(FailureDetail::ProxySignInNeeded), "{kind:?}");
    }
}

#[tokio::test]
async fn a_proxy_that_will_not_connect_says_why() {
    let cases = [
        (
            ProxyProtocol::Http,
            ProxyAnswer::Status(403),
            ProxyKind::Http,
            "it answered 403",
        ),
        (
            ProxyProtocol::Socks5,
            ProxyAnswer::Reply(5),
            ProxyKind::Socks5,
            "connection refused",
        ),
    ];
    for (protocol, answer, kind, reason) in cases {
        let failure = failing(protocol, answer, kind).await;

        assert_eq!(failure.kind, JobErrorKind::Network, "{kind:?}");
        assert_eq!(failure.retry, Retry::Transient, "{kind:?}");
        assert_eq!(failure.detail, None, "{kind:?}");
        let expected = format!("the proxy would not connect: {reason}");
        assert!(failure.message.contains(&expected), "{}", failure.message);
    }
}

#[tokio::test]
async fn an_answer_header_past_its_bound_is_not_read_to_its_end() {
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::LongHeader(15 * 1024)).await;
    through
        .download(through.target(), through.manual(ProxyKind::Http))
        .await
        .expect("a header within the bound is read");

    let failure = failing(
        ProxyProtocol::Http,
        ProxyAnswer::LongHeader(17 * 1024),
        ProxyKind::Http,
    )
    .await;

    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.detail, None);
    assert!(
        failure.message.contains("before the end of its header"),
        "{}",
        failure.message
    );
}

#[tokio::test]
async fn a_silent_proxy_fails_at_the_read_timeout_on_the_engine_clock() {
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let through = Through::on(ProxyProtocol::Http, ProxyAnswer::Silent, clock.clone()).await;
    let timeout = Duration::from_secs(30);
    let request = through.request(through.target(), through.manual(ProxyKind::Http), Some(timeout));
    let mut open = pin!(through.http.open(request));

    tokio::select! {
        biased;
        _ = &mut open => panic!("the proxy never answers"),
        () = through.proxy.asked_at_least(1) => {}
    }
    clock.advance(timeout);
    let polled = poll_fn(|context| Poll::Ready(open.as_mut().poll(context))).await;

    let Poll::Ready(Err(ProtocolError::Failed(failure))) = polled else {
        panic!("the request fails once the read timeout passes");
    };
    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.detail, Some(FailureDetail::ProxyUnreachable));
    assert!(
        failure.message.contains("the proxy sent nothing for 30s"),
        "{}",
        failure.message
    );
}
