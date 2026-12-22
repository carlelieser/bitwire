//! The digest fields a server sends, as the HTTP adapter reports them:
//! whole-file digests on the probe, and each response's own on its stream.

use std::ops::Range;
use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::checksum::{Algorithm, ChecksumScope};
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{ByteStream, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_testkit::server::{DigestField, FaultServer, Resource};
use bytes::Bytes;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const PATH: &str = "/files/alphabet.txt";

async fn serving(digests: Vec<DigestField>) -> (FaultServer, SourceRef) {
    let server = FaultServer::start().await;
    let resource = Resource {
        digests,
        ..Resource::new(Bytes::from_static(BODY))
    };
    server.serve(PATH, resource);
    let source = SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::Url(server.url(PATH)),
        state: None,
    };
    (server, source)
}

fn http() -> HttpProtocol {
    HttpProtocol::new(Arc::new(bw_runtime::TokioClock)).expect("client builds")
}

async fn open(source: &SourceRef, range: Range<u64>) -> Box<dyn ByteStream> {
    let request = RangeRequest {
        source: source.clone(),
        context: RequestContext::default(),
        options: RequestOptions::default(),
        range,
        validator: None,
    };
    http().open(request).await.expect("range opens")
}

fn sha256_of(bytes: &[u8]) -> Vec<u8> {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).to_vec()
}

#[tokio::test]
async fn a_partial_response_reports_the_digest_of_its_own_range() {
    let (_server, source) = serving(vec![DigestField::ContentDigest]).await;

    let stream = open(&source, 10..20).await;

    let digests = stream
        .content_digests()
        .expect("the response sent Content-Digest");
    assert_eq!(digests.covers, 10..20);
    assert_eq!(digests.digests[0].0, Algorithm::Sha256);
    assert_eq!(digests.digests[0].1.as_bytes(), sha256_of(&BODY[10..20]));
}

#[tokio::test]
async fn content_md5_stands_in_when_content_digest_is_absent() {
    let (_server, source) = serving(vec![DigestField::ContentMd5]).await;

    let stream = open(&source, 0..RangeRequest::OPEN_END).await;

    let digests = stream.content_digests().expect("the response sent Content-MD5");
    assert_eq!(digests.covers, 0..BODY.len() as u64);
    assert_eq!(digests.digests[0].0, Algorithm::Md5);
}

#[tokio::test]
async fn the_probe_reads_the_obsolete_digest_as_the_whole_file() {
    let (_server, source) = serving(vec![DigestField::Digest, DigestField::ContentDigest]).await;

    let probe = http()
        .probe(&source, &RequestContext::default(), RequestOptions::default())
        .await
        .expect("probe");

    assert_eq!(
        probe.digests.len(),
        1,
        "the content digest of the probe's byte is not the file's"
    );
    assert_eq!(probe.digests[0].scope, ChecksumScope::WholeFile);
    assert_eq!(probe.digests[0].expected.as_bytes(), sha256_of(BODY));
}

#[tokio::test]
async fn ranges_ask_for_content_digests() {
    let (server, source) = serving(Vec::new()).await;

    let stream = open(&source, 0..10).await;

    assert!(stream.content_digests().is_none());
    let asked = server.requests()[0]
        .header("want-content-digest")
        .map(str::to_owned);
    assert_eq!(asked.as_deref(), Some("sha-256=10, sha-512=5"));
}
