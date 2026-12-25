//! Whom a silence is blamed on (F-2.5): the proxy only while a proxied
//! request is still connecting; a direct request's silence, and a target's
//! once the proxy has passed its request on, are the target's own.

use std::future::{Future, pending, poll_fn};
use std::io;
use std::net::IpAddr;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use async_trait::async_trait;
use bw_adapter_http::{HttpProtocol, NameLookup};
use bw_core::ports::{AdapterFailure, ByteStream, ProtocolError, ProtocolPort};
use bw_core::proxy::{Bypass, ProxyKind, ProxySettings};
use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use bw_testkit::server::{Fault, Gate, ProxyAnswer, ProxyProtocol};
use tokio::sync::Notify;

use crate::support::PATH;
use crate::support::proxies::{Setup, TARGET, Through};

const TIMEOUT: Duration = Duration::from_secs(30);

/// A lookup that never answers, and says when it was asked.
#[derive(Default)]
struct Unanswered {
    asked: Notify,
}

#[async_trait]
impl NameLookup for Unanswered {
    async fn lookup(&self, _host: &str) -> io::Result<Vec<IpAddr>> {
        self.asked.notify_one();
        pending().await
    }
}

/// How `open` fails once `clock` moves past the read timeout.
async fn failure_after_timeout<F>(clock: &ManualClock, mut open: Pin<&mut F>) -> AdapterFailure
where
    F: Future<Output = Result<Box<dyn ByteStream>, ProtocolError>>,
{
    clock.advance(TIMEOUT);
    let polled = poll_fn(|context| Poll::Ready(open.as_mut().poll(context))).await;
    let Poll::Ready(Err(ProtocolError::Failed(failure))) = polled else {
        panic!("the request fails once its read timeout passes");
    };
    failure
}

fn assert_blamed_on_the_target(failure: &AdapterFailure) {
    assert_eq!(failure.detail, None, "{}", failure.message);
    assert!(failure.message.starts_with(TARGET), "{}", failure.message);
    assert!(
        failure.message.contains("sent nothing for 30s"),
        "{}",
        failure.message
    );
    assert!(!failure.message.contains("proxy"), "{}", failure.message);
}

fn clock() -> Arc<ManualClock> {
    Arc::new(ManualClock::new(Timestamp(1_700_000_000)))
}

#[tokio::test]
async fn a_direct_request_that_never_connects_is_its_own_silence() {
    let clock = clock();
    let through = Through::start(ProxyProtocol::Http, ProxyAnswer::Tunnel).await;
    let lookup = Arc::new(Unanswered::default());
    let http = HttpProtocol::over(lookup.clone(), Vec::new(), clock.clone()).expect("client builds");
    let bypassed = ProxySettings {
        bypass: Bypass::parse([TARGET]).expect("valid entry"),
        ..through.manual(ProxyKind::Http)
    };
    let request = through.request(through.target(), bypassed, Some(TIMEOUT));
    let mut open = pin!(http.open(request));

    tokio::select! {
        biased;
        _ = &mut open => panic!("the lookup never answers"),
        () = lookup.asked.notified() => {}
    }
    let failure = failure_after_timeout(&clock, open).await;

    assert_blamed_on_the_target(&failure);
    assert!(through.proxy.asked().is_empty(), "{:?}", through.proxy.asked());
}

#[tokio::test]
async fn a_target_silent_behind_a_forwarding_proxy_is_blamed_itself() {
    let clock = clock();
    let through = Through::with(Setup {
        clock: clock.clone(),
        ..Setup::new(ProxyProtocol::Http, ProxyAnswer::Tunnel)
    })
    .await;
    let gate = Gate::new();
    through.server.inject(PATH, Fault::HeldHeaders(gate.clone()));
    let request = through.request(through.target(), through.manual(ProxyKind::Http), Some(TIMEOUT));
    let mut open = pin!(through.http.open(request));

    tokio::select! {
        biased;
        _ = &mut open => panic!("the target never answers"),
        () = gate.held() => {}
    }
    let failure = failure_after_timeout(&clock, open).await;

    assert_blamed_on_the_target(&failure);
}
