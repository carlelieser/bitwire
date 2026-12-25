//! The RPC `xtask bench` speaks by hand, over a socket whose other end the
//! test plays: what it does with silence, a malformed reply, and a huge one.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use serde_json::{Value, json};
use xtask::measure::rpc::Rpc;

/// More time than a test that gets its replies waits for.
const PLENTY: Duration = Duration::from_secs(30);
const SOON: Duration = Duration::from_millis(1);

/// A connection to a peer the test writes to.
fn pair(timeout: Duration) -> (Rpc, UnixStream) {
    let (ours, peer) = UnixStream::pair().expect("a socket pair");
    (Rpc::over(ours, timeout).expect("timeouts"), peer)
}

fn send(peer: &mut UnixStream, message: &Value) {
    let bytes = serde_json::to_vec(message).expect("JSON serializes");
    let len = u32::try_from(bytes.len()).expect("a small message");
    peer.write_all(&len.to_be_bytes()).expect("write the length");
    peer.write_all(&bytes).expect("write the message");
}

#[test]
fn an_error_reply_without_an_id_fails_the_call() {
    let (mut rpc, mut peer) = pair(PLENTY);
    let error = json!({ "code": -32700, "message": "parse error" });
    send(
        &mut peer,
        &json!({ "jsonrpc": "2.0", "id": null, "error": error }),
    );

    let failed = rpc.job("7").expect_err("the call fails");

    assert_eq!(failed, "job.get: error -32700: parse error");
}

#[test]
fn notifications_before_the_reply_are_skipped() {
    let (mut rpc, mut peer) = pair(PLENTY);
    send(
        &mut peer,
        &json!({ "jsonrpc": "2.0", "method": "job.changed", "params": {} }),
    );
    let job = json!({ "state": "running", "completedBytes": 5 });
    send(&mut peer, &json!({ "jsonrpc": "2.0", "id": 1, "result": job }));

    let job = rpc.job("7").expect("job.get");

    assert_eq!((job.state.as_str(), job.completed_bytes), ("running", 5));
}

#[test]
fn a_message_over_16_mib_is_refused_before_it_is_read() {
    let (mut rpc, mut peer) = pair(PLENTY);
    peer.write_all(&(16_u32 * 1024 * 1024 + 1).to_be_bytes())
        .expect("write the length");

    let failed = rpc.job("7").expect_err("the call fails");

    assert!(failed.contains("exceeds the 16 MiB limit"), "{failed}");
}

#[test]
fn a_silent_peer_times_the_call_out() {
    let (mut rpc, _peer) = pair(SOON);

    let failed = rpc.job("7").expect_err("the call fails");

    assert!(failed.contains("timed out"), "{failed}");
}
