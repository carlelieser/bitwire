//! A header the request cannot carry fails the download by its place in
//! the options, never by its name or value, since the message reaches the
//! job's state and log.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, Secret, SourceRef};
use bw_testkit::fakes::PausedClock;
use bw_testkit::server::{FaultServer, Resource};
use bytes::Bytes;

const NAME: &str = "X-N4me-S3cret";

#[tokio::test(start_paused = true)]
async fn an_invalid_header_is_named_by_its_place_alone() {
    let server = FaultServer::start().await;
    server.serve("/file", Resource::new(Bytes::from_static(b"body")));
    let port = HttpProtocol::new(Arc::new(PausedClock::default())).expect("client builds");
    let headers = [(NAME, "fine"), (NAME, "v4lue\u{7f}s3cret")];
    let request = RangeRequest {
        source: SourceRef {
            id: SourceId::from_parts(1, 1),
            resource: ResourceId::from_parts(1, 2),
            locator: Locator::Url(server.url("/file")),
            state: None,
        },
        context: RequestContext {
            headers: headers
                .map(|(name, value)| (name.to_owned(), Secret::new(value)))
                .into(),
            origin: Some(server.url("/file").origin()),
            ..RequestContext::default()
        },
        options: RequestOptions::default(),
        range: 0..4,
        validator: None,
    };

    let Err(ProtocolError::Failed(failure)) = port.open(request).await.map(|_| ()) else {
        panic!("the request was sent");
    };

    assert!(failure.message.contains("headers[1]"), "{}", failure.message);
    assert!(!failure.message.contains("N4me"), "{}", failure.message);
    assert!(!failure.message.contains("s3cret"), "{}", failure.message);
    assert_eq!(server.requests().len(), 0, "nothing was sent");
}
