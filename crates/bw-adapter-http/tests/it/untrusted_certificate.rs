//! A certificate the system does not trust is named as untrusted on every
//! OS; one that is bad for another reason is not.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, FailureDetail, ProtocolError, ProtocolPort};
use bw_core::request::{RequestContext, RequestOptions, SourceRef};
use bw_testkit::fakes::PausedClock;
use bw_testkit::server::{FaultServer, Resource};
use bytes::Bytes;

const PATH: &str = "/files/data.bin";

fn probed(server: &FaultServer) -> SourceRef {
    server.serve(PATH, Resource::new(Bytes::from_static(b"0123456789")));
    SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::Url(server.url(PATH)),
        state: None,
    }
}

async fn refusal(port: &HttpProtocol, server: &FaultServer) -> AdapterFailure {
    let error = port
        .probe(
            &probed(server),
            &RequestContext::default(),
            RequestOptions::default(),
        )
        .await
        .expect_err("the certificate is refused");
    match error {
        ProtocolError::Failed(failure) => failure,
        ProtocolError::NeedsInput(_) => panic!("http never asks for input"),
    }
}

fn trusting(server: &FaultServer) -> HttpProtocol {
    HttpProtocol::trusting(
        server.root_certificate().into_iter().collect(),
        Arc::new(PausedClock::default()),
    )
    .expect("client builds")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_self_signed_certificate_is_named_untrusted() {
    let server = FaultServer::start_self_signed().await;
    let port = HttpProtocol::new(Arc::new(PausedClock::default())).expect("client builds");

    let failure = refusal(&port, &server).await;

    assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
    let detail = Some(FailureDetail::UntrustedCertificate);
    assert_eq!(failure.detail, detail, "{}", failure.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_certificate_from_an_unknown_ca_is_named_untrusted() {
    let server = FaultServer::start_tls().await;
    let port = HttpProtocol::new(Arc::new(PausedClock::default())).expect("client builds");

    let failure = refusal(&port, &server).await;

    assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
    let detail = Some(FailureDetail::UntrustedCertificate);
    assert_eq!(failure.detail, detail, "{}", failure.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_expired_certificate_is_not_named_untrusted() {
    let server = FaultServer::start_expired().await;

    let failure = refusal(&trusting(&server), &server).await;

    assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
    assert_eq!(failure.detail, None, "{}", failure.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_certificate_for_another_name_is_not_named_untrusted() {
    let server = FaultServer::start_wrong_name().await;

    let failure = refusal(&trusting(&server), &server).await;

    assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
    assert_eq!(failure.detail, None, "{}", failure.message);
}
