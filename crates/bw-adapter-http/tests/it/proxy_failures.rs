//! How a request fails on its proxy (F-2.5), always with a detail that
//! names the proxy: one that can't be reached or goes silent is `network`
//! with `proxy_unreachable`; one that won't connect, or answers past its
//! header's bound, is `network` with `proxy_refused`, retried unless its
//! policy forbids the target; TLS with an `https` proxy is `tls` with
//! `proxy`, its certificate always checked; a sign-in is `auth_required`.
//! An HTTP proxy's `403` to a request in absolute form reads as the
//! target's.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::Poll;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ClockPort, FailureDetail, ProtocolError, ProtocolPort, Retry};
use bw_core::proxy::{ProxyKind, ProxyUse};
use bw_core::request::RequestOptions;
use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use bw_testkit::server::{ProxyAnswer, ProxyProtocol};
use tokio::net::TcpListener;

use crate::support::proxies::{Serving, Setup, Through};

const MAX_HEADER: usize = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);

/// A source served over HTTPS, so an HTTP proxy is asked to `CONNECT`.
fn https(protocol: ProxyProtocol, answer: ProxyAnswer) -> Setup {
    Setup {
        serving: Serving::Https,
        ..Setup::new(protocol, answer)
    }
}

async fn failing(setup: Setup, kind: ProxyKind) -> AdapterFailure {
    let through = Through::with(setup).await;
    let downloaded = through.download(through.target(), through.manual(kind)).await;
    downloaded.expect_err("the proxy fails the request")
}

fn assert_refused(failure: &AdapterFailure, retry: Retry, reason: &str) {
    assert_eq!(failure.kind, JobErrorKind::Network, "{reason}");
    assert_eq!(failure.retry, retry, "{reason}");
    assert_eq!(failure.detail, Some(FailureDetail::ProxyRefused), "{reason}");
    let expected = format!("the proxy would not connect: {reason}");
    assert!(failure.message.contains(&expected), "{}", failure.message);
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
        (
            Setup::new(ProxyProtocol::Http, ProxyAnswer::Status(407)),
            ProxyKind::Http,
        ),
        (
            https(ProxyProtocol::Http, ProxyAnswer::Status(407)),
            ProxyKind::Http,
        ),
        (
            Setup::new(ProxyProtocol::Socks5, ProxyAnswer::NoMethod),
            ProxyKind::Socks5,
        ),
    ];
    for (setup, kind) in cases {
        let failure = failing(setup, kind).await;

        assert_eq!(failure.kind, JobErrorKind::AuthRequired, "{kind:?}");
        assert_eq!(failure.retry, Retry::Fatal, "{kind:?}");
        assert_eq!(failure.detail, Some(FailureDetail::ProxySignInNeeded), "{kind:?}");
    }
}

#[tokio::test]
async fn a_refusal_by_the_proxys_policy_is_not_retried() {
    let forbidden = failing(
        https(ProxyProtocol::Http, ProxyAnswer::Status(403)),
        ProxyKind::Http,
    )
    .await;
    let not_allowed = failing(
        Setup::new(ProxyProtocol::Socks5, ProxyAnswer::Reply(2)),
        ProxyKind::Socks5,
    )
    .await;

    assert_refused(&forbidden, Retry::Fatal, "it answered 403");
    assert_refused(&not_allowed, Retry::Fatal, "connection not allowed by ruleset");
}

#[tokio::test]
async fn an_http_proxys_403_to_a_request_in_absolute_form_is_the_targets() {
    let forbidden = failing(
        Setup::new(ProxyProtocol::Http, ProxyAnswer::Status(403)),
        ProxyKind::Http,
    )
    .await;

    assert_eq!(forbidden.kind, JobErrorKind::LinkExpired);
    assert_eq!(forbidden.retry, Retry::Fatal);
    assert_eq!(forbidden.detail, None);
}

#[tokio::test]
async fn a_refusal_that_may_pass_later_is_retried() {
    let unavailable = failing(
        https(ProxyProtocol::Http, ProxyAnswer::Status(503)),
        ProxyKind::Http,
    )
    .await;
    let refused = failing(
        Setup::new(ProxyProtocol::Socks5, ProxyAnswer::Reply(5)),
        ProxyKind::Socks5,
    )
    .await;

    assert_refused(&unavailable, Retry::Transient, "it answered 503");
    assert_refused(&refused, Retry::Transient, "connection refused");
}

#[tokio::test]
async fn an_answer_header_past_16_kib_is_refused_unread() {
    let through = Through::with(https(ProxyProtocol::Http, ProxyAnswer::LongHeader(MAX_HEADER))).await;
    through
        .download(through.target(), through.manual(ProxyKind::Http))
        .await
        .expect("a header of 16 KiB is read");

    let failure = failing(
        https(ProxyProtocol::Http, ProxyAnswer::LongHeader(MAX_HEADER + 1)),
        ProxyKind::Http,
    )
    .await;

    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.detail, Some(FailureDetail::ProxyRefused));
    assert!(
        failure.message.contains("before the end of its header"),
        "{}",
        failure.message
    );
}

#[tokio::test]
async fn an_https_proxy_is_always_checked_against_the_trusted_roots() {
    let untrusted = Setup {
        trusts_proxy: false,
        ..Setup::new(ProxyProtocol::Https, ProxyAnswer::Tunnel)
    };
    let through = Through::with(untrusted).await;
    let listed = RequestOptions {
        proxy: through.manual(ProxyKind::Https),
        insecure_hosts: InsecureHosts::parse(["127.0.0.1"]).expect("a host"),
        ..RequestOptions::default()
    };

    let failures = [
        through
            .download(through.target(), through.manual(ProxyKind::Https))
            .await,
        through.download_with(through.target(), listed).await,
    ];

    for failure in failures {
        let failure = failure.expect_err("the proxy's certificate is not trusted");
        assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
        assert_eq!(failure.retry, Retry::Fatal);
        assert_eq!(failure.detail, Some(FailureDetail::Proxy));
    }
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
}

/// A manual clock on which each wait is due a millisecond before the one
/// started just before it: the request's own wait, which starts after the
/// proxy handshake's, runs out first, as it can on a real clock.
struct Staggered {
    clock: Arc<ManualClock>,
    waits: AtomicU32,
}

#[async_trait]
impl ClockPort for Staggered {
    fn now(&self) -> Instant {
        self.clock.now()
    }

    fn wall(&self) -> Timestamp {
        self.clock.wall()
    }

    fn since_boot(&self) -> Duration {
        self.clock.since_boot()
    }

    async fn sleep(&self, duration: Duration) {
        let earlier = self.waits.fetch_add(1, Ordering::Relaxed);
        let sooner = Duration::from_millis(u64::from(earlier));
        self.clock.sleep(duration.saturating_sub(sooner)).await;
    }
}

/// How a request through a silent `CONNECT` proxy fails once the engine's
/// clock moves by `advance`.
async fn silent_failure(
    clock: Arc<ManualClock>,
    engine: Arc<dyn ClockPort>,
    advance: Duration,
) -> AdapterFailure {
    let setup = Setup {
        clock: engine,
        ..https(ProxyProtocol::Http, ProxyAnswer::Silent)
    };
    let through = Through::with(setup).await;
    let request = through.request(through.target(), through.manual(ProxyKind::Http), Some(TIMEOUT));
    let mut open = pin!(through.http.open(request));

    tokio::select! {
        biased;
        _ = &mut open => panic!("the proxy never answers"),
        () = through.proxy.asked_at_least(1) => {}
    }
    clock.advance(advance);
    let polled = poll_fn(|context| Poll::Ready(open.as_mut().poll(context))).await;
    let Poll::Ready(Err(ProtocolError::Failed(failure))) = polled else {
        panic!("the request fails once a read timeout passes");
    };
    failure
}

fn assert_silent_proxy(failure: &AdapterFailure) {
    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.detail, Some(FailureDetail::ProxyUnreachable));
    assert!(
        failure.message.contains("the proxy sent nothing for 30s"),
        "{}",
        failure.message
    );
}

#[tokio::test]
async fn a_silent_proxy_fails_at_the_read_timeout_on_the_engine_clock() {
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));

    let failure = silent_failure(clock.clone(), clock, TIMEOUT).await;

    assert_silent_proxy(&failure);
}

#[tokio::test]
async fn a_silent_proxy_is_blamed_when_the_requests_own_wait_runs_out_first() {
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let staggered = Arc::new(Staggered {
        clock: clock.clone(),
        waits: AtomicU32::new(0),
    });

    let failure = silent_failure(clock, staggered, TIMEOUT - Duration::from_millis(1)).await;

    assert_silent_proxy(&failure);
}
