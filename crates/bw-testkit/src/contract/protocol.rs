//! `ProtocolPort`: a probe reports the source's size, and every opened
//! range yields exactly the bytes of that range.

use std::ops::Range;

use bw_core::locator::Handles;
use bw_core::ports::{ByteStream, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bytes::Bytes;

/// A source the adapter can reach and the exact bytes it serves.
#[derive(Clone, Debug)]
pub struct Fixture {
    pub source: SourceRef,
    /// At least 16 bytes, so the suite can open ranges inside it.
    pub body: Bytes,
}

pub async fn run(port: &dyn ProtocolPort, fixture: &Fixture) {
    assert!(fixture.body.len() >= 16, "protocol fixture body is too short");
    claims_the_fixture_source(port, fixture);
    probe_reports_the_size(port, fixture).await;
    let len = fixture.body.len() as u64;
    for range in [0..len, 3..11, 5..RangeRequest::OPEN_END, len - 1..len] {
        open_yields_exactly_the_range(port, fixture, range).await;
    }
}

fn claims_the_fixture_source(port: &dyn ProtocolPort, fixture: &Fixture) {
    let claim = port.handles(&fixture.source.locator);
    assert_ne!(claim, Handles::No, "adapter does not claim its own fixture");
}

async fn probe_reports_the_size(port: &dyn ProtocolPort, fixture: &Fixture) {
    let probe = port
        .probe(
            &fixture.source,
            &RequestContext::default(),
            RequestOptions::default(),
        )
        .await;
    let probe = probe.unwrap_or_else(|error| panic!("probe failed: {error}"));
    if let Some(size) = probe.size {
        assert_eq!(size, fixture.body.len() as u64, "probe reported the wrong size");
    }
}

async fn open_yields_exactly_the_range(port: &dyn ProtocolPort, fixture: &Fixture, range: Range<u64>) {
    let request = RangeRequest {
        source: fixture.source.clone(),
        context: RequestContext::default(),
        options: RequestOptions::default(),
        range: range.clone(),
        validator: None,
    };
    let stream = port.open(request).await;
    let stream = stream.unwrap_or_else(|error| panic!("open {range:?} failed: {error}"));
    let body = drain(stream).await;
    let len = fixture.body.len() as u64;
    let expected = fixture
        .body
        .slice(slice_index(range.start)..slice_index(range.end.min(len)));
    assert!(
        body == expected,
        "open {range:?} yielded {} bytes that differ from the source",
        body.len()
    );
}

async fn drain(mut stream: Box<dyn ByteStream>) -> Vec<u8> {
    let mut body = Vec::new();
    while let Some(chunk) = stream
        .next_chunk()
        .await
        .unwrap_or_else(|error| panic!("read failed: {error}"))
    {
        body.extend_from_slice(&chunk);
    }
    body
}

fn slice_index(offset: u64) -> usize {
    usize::try_from(offset).expect("fixture offsets fit in usize")
}
