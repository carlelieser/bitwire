//! A server that asks for a sign-in: a job with no credentials fails with
//! `auth_required` and never retries.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RequestContext, RequestOptions, SourceRef};
use bw_runtime::TokioClock;
use bw_testkit::server::{Fault, FaultServer, Resource};
use bytes::Bytes;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const PATH: &str = "/files/alphabet.txt";

async fn serving() -> (FaultServer, SourceRef) {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    let source = SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::Url(server.url(PATH)),
        state: None,
    };
    (server, source)
}

fn http() -> HttpProtocol {
    HttpProtocol::new(Arc::new(TokioClock)).expect("client builds")
}

async fn probe_failure(source: &SourceRef, context: &RequestContext) -> AdapterFailure {
    let probed = http().probe(source, context, RequestOptions::default()).await;
    match probed.expect_err("the probe must fail") {
        ProtocolError::Failed(failure) => failure,
        ProtocolError::NeedsInput(_) => panic!("http never asks for input"),
    }
}

#[tokio::test]
async fn a_sign_in_the_job_cannot_give_fails_it_for_good() {
    for status in [401, 407] {
        let (server, source) = serving().await;
        server.inject(PATH, Fault::Status(status));

        let failure = probe_failure(&source, &RequestContext::default()).await;

        assert_eq!(failure.kind, JobErrorKind::AuthRequired, "{status}");
        assert_eq!(failure.retry, Retry::Fatal, "{status}");
        assert_eq!(failure.status, Some(status));
    }
}
