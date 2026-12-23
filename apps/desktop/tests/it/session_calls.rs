//! Calls on the shell's shared session, over in-memory connections: a slow
//! call holds up no other, and a call whose connection breaks after a new
//! session replaced its own leaves the new one open.
//!
//! One thread and paused time: the clock moves only once every task is
//! parked, so broken code fails fast instead of hanging.

use std::sync::Arc;
use std::time::Duration;

use bitwire_desktop::call_failure::CallFailure;
use bitwire_desktop::session::{OnClient, Slot};
use bw_core::api::{frame_header, frame_len};
use bw_rpc_client::Client;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const LONG: Duration = Duration::from_secs(3600);

struct Open(Arc<Client>);

impl OnClient for Open {
    fn client(&self) -> &Arc<Client> {
        &self.0
    }
}

fn connection() -> (Arc<Client>, DuplexStream) {
    let (client, engine) = tokio::io::duplex(64 * 1024);
    (Arc::new(Client::over(client)), engine)
}

async fn request(engine: &mut DuplexStream) -> Value {
    let mut header = [0; 4];
    engine.read_exact(&mut header).await.expect("read");
    let mut body = vec![0; frame_len(header).expect("frame")];
    engine.read_exact(&mut body).await.expect("read");
    serde_json::from_slice(&body).expect("JSON")
}

async fn answer(engine: &mut DuplexStream, asked: &Value, result: Value) {
    let reply = json!({ "jsonrpc": "2.0", "id": asked["id"], "result": result });
    let bytes = serde_json::to_vec(&reply).expect("JSON");
    engine
        .write_all(&frame_header(bytes.len()).expect("frame"))
        .await
        .expect("write");
    engine.write_all(&bytes).await.expect("write");
}

async fn opened(slot: &Slot<Open>, client: &Arc<Client>) {
    *slot.lock().await = Some(Open(Arc::clone(client)));
}

#[tokio::test(start_paused = true)]
async fn a_call_waiting_for_its_reply_holds_up_no_later_call() {
    let slot = Slot::default();
    let (client, mut engine) = connection();
    opened(&slot, &client).await;
    let mut slow = Box::pin(slot.call("job.previewNames", json!({}), drop));
    let not_yet = tokio::time::timeout(LONG, &mut slow).await;
    assert!(
        not_yet.is_err(),
        "the slow call was answered before the engine replied"
    );
    let slow_asked = request(&mut engine).await;

    let fast = slot.call("job.pause", json!({}), drop);
    let engine_side = async {
        let fast_asked = request(&mut engine).await;
        answer(&mut engine, &fast_asked, json!("fast")).await;
    };
    let both = tokio::time::timeout(LONG, async { tokio::join!(fast, engine_side) }).await;

    let (fast, ()) = both.expect("the fast call waited for the slow one");
    assert_eq!(fast.expect("fast"), json!("fast"));
    answer(&mut engine, &slow_asked, json!("slow")).await;
    assert_eq!(slow.await.expect("slow"), json!("slow"));
}

#[tokio::test(start_paused = true)]
async fn a_call_whose_connection_breaks_after_a_reconnect_fails_and_leaves_the_new_session_open() {
    let slot = Slot::default();
    let (old, mut old_engine) = connection();
    let (new, _new_engine) = connection();
    opened(&slot, &old).await;
    let ended = std::cell::Cell::new(false);
    let mut waiting = Box::pin(slot.call("job.list", json!({}), |_| ended.set(true)));
    let not_yet = tokio::time::timeout(LONG, &mut waiting).await;
    assert!(not_yet.is_err(), "the call ended before its connection did");
    request(&mut old_engine).await;

    tokio::time::timeout(LONG, opened(&slot, &new))
        .await
        .expect("the waiting call held the session");
    drop(old_engine);
    let failed = tokio::time::timeout(LONG, waiting)
        .await
        .expect("the call never ended");

    assert!(matches!(failed, Err(CallFailure::Closed { .. })), "{failed:?}");
    assert!(!ended.get(), "the replacement session was ended");
    let kept = slot.lock().await;
    assert!(kept.as_ref().is_some_and(|open| Arc::ptr_eq(&open.0, &new)));
}

#[tokio::test(start_paused = true)]
async fn a_call_whose_connection_breaks_ends_its_own_session() {
    let slot = Slot::default();
    let (client, mut engine) = connection();
    opened(&slot, &client).await;
    let ended = std::cell::Cell::new(false);
    let calling = slot.call("job.list", json!({}), |_| ended.set(true));
    let engine_side = async {
        request(&mut engine).await;
        drop(engine);
    };

    let both = tokio::time::timeout(LONG, async { tokio::join!(calling, engine_side) }).await;

    let (failed, ()) = both.expect("the call never ended");
    assert!(matches!(failed, Err(CallFailure::Closed { .. })), "{failed:?}");
    assert!(ended.get());
    assert!(slot.lock().await.is_none());
}
