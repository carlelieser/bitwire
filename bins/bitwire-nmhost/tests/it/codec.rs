//! The browser's framing: a 4-byte length in native byte order, then JSON.

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex};

use bitwire_nmhost::codec::{self, WriteError};
use bitwire_nmhost::protocol::{Body, MAX_FRAME_BYTES};

/// A stream with one frame already in it, as the browser would send it.
async fn stream_of(body: &[u8]) -> DuplexStream {
    let (reader, mut writer) = duplex(2 * MAX_FRAME_BYTES);
    let len = u32::try_from(body.len()).expect("a frame");
    writer.write_all(&len.to_ne_bytes()).await.expect("write");
    writer.write_all(body).await.expect("write");
    drop(writer);
    reader
}

async fn frame_of(request: Value) -> DuplexStream {
    stream_of(&serde_json::to_vec(&request).expect("a request")).await
}

#[tokio::test]
async fn a_request_round_trips_in_the_browser_s_own_framing() {
    let mut reader = frame_of(json!({ "id": 7, "type": "hello", "protocol": 1 })).await;
    let read = codec::read(&mut reader)
        .await
        .expect("a read")
        .expect("a request");
    assert_eq!(read.id, 7);
    assert!(matches!(read.body, Body::Hello { protocol: 1 }));
}

#[tokio::test]
async fn the_end_of_a_port_reads_as_no_more_frames() {
    let (mut reader, writer) = duplex(16);
    drop(writer);
    assert!(codec::read(&mut reader).await.expect("a read").is_none());
}

#[tokio::test]
async fn a_frame_over_the_limit_is_refused_without_reading_it() {
    let (mut reader, mut writer) = duplex(16);
    let len = u32::try_from(MAX_FRAME_BYTES + 1).expect("a length");
    writer.write_all(&len.to_ne_bytes()).await.expect("write");
    let error = codec::read(&mut reader).await.expect_err("refused");
    assert!(error.to_string().contains("1048577"), "{error}");
}

#[tokio::test]
async fn a_frame_that_is_not_a_request_is_refused() {
    for body in [
        r#"{"type":"hello","protocol":1}"#,
        r#"{"id":1}"#,
        r#"{"id":1,"type":"nope"}"#,
        r#"{"id":1,"type":"capture"}"#,
        r#"{"id":1,"type":"hello"}"#,
        "not JSON",
    ] {
        let mut reader = stream_of(body.as_bytes()).await;
        let error = codec::read(&mut reader).await.expect_err("refused");
        assert!(matches!(error.kind(), std::io::ErrorKind::InvalidData), "{body}");
    }
}

#[tokio::test]
async fn a_reply_over_the_limit_is_reported_as_too_large() {
    let (reader, mut writer) = duplex(16);
    let reply = json!({ "id": 1, "result": "x".repeat(MAX_FRAME_BYTES) });
    let error = codec::write(&mut writer, &reply).await.expect_err("too large");
    assert!(matches!(error, WriteError::TooLarge(len) if len > MAX_FRAME_BYTES));
    drop(reader);
}

#[tokio::test]
async fn a_reply_writes_its_length_first() {
    let (mut reader, mut writer) = duplex(2 * MAX_FRAME_BYTES);
    let reply = json!({ "id": 1, "result": null });
    codec::write(&mut writer, &reply).await.expect("write");
    let mut header = [0; 4];
    reader.read_exact(&mut header).await.expect("read");
    let expected = u32::try_from(serde_json::to_vec(&reply).expect("bytes").len()).expect("a length");
    assert_eq!(u32::from_ne_bytes(header), expected);
}
