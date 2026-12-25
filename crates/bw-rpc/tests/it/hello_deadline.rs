//! A connection that has not completed `api.hello` within 10 s is closed
//! by the server (#288); one that has is served as before.

use std::sync::Arc;
use std::time::Duration;

use crate::support::raw::send;
use crate::support::{Peer, TOKEN, hello, server};
use bw_rpc::serve_connection;
use serde_json::Value;
use tokio::io::{AsyncReadExt, DuplexStream};
use tokio::time::{Instant, advance, timeout};

const HELLO_DEADLINE: Duration = Duration::from_secs(10);
/// Longer than any wait here, on paused time, which moves only once every
/// task waits.
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

/// A client connected to a fresh server, which has sent nothing yet.
async fn connected() -> DuplexStream {
    let config = server(Arc::default(), Arc::default()).await;
    let (client, engine_end) = tokio::io::duplex(64 * 1024);
    tokio::spawn(serve_connection(engine_end, config));
    client
}

/// When the server closes the connection, after skipping what it sent.
async fn closed_at(client: &mut DuplexStream) -> Instant {
    let drained = async {
        let mut sent = Vec::new();
        client.read_to_end(&mut sent).await.expect("read");
    };
    timeout(PATIENCE, drained)
        .await
        .expect("the server closed the connection");
    Instant::now()
}

#[tokio::test(start_paused = true)]
async fn a_connection_silent_past_the_deadline_is_closed() {
    let start = Instant::now();
    let mut client = connected().await;

    assert_eq!(closed_at(&mut client).await - start, HELLO_DEADLINE);
}

#[tokio::test(start_paused = true)]
async fn a_refused_hello_does_not_stop_the_deadline() {
    let start = Instant::now();
    let mut client = connected().await;
    send(&mut client, "api.hello", hello("0123456789abcdeX", &[1])).await;

    assert_eq!(closed_at(&mut client).await - start, HELLO_DEADLINE);
}

#[tokio::test(start_paused = true)]
async fn a_hello_before_the_deadline_is_served_past_it() {
    let mut peer = Peer::start().await;
    advance(HELLO_DEADLINE - Duration::from_secs(1)).await;

    let greeted = peer.call("api.hello", hello(TOKEN, &[1])).await;
    advance(HELLO_DEADLINE).await;
    let status = peer.call("engine.status", Value::Null).await;

    assert!(greeted.error.is_none(), "hello failed: {greeted:?}");
    assert!(status.error.is_none(), "not served: {status:?}");
}
