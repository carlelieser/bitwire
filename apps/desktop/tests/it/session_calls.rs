//! Calls on the shell's shared session, over in-memory connections: a slow
//! call holds up no other, a call whose connection breaks ends its own
//! session and no newer one, and every call sent on an older session has
//! failed, with that session's generation, before a newer one is announced
//! (#373).
//!
//! One thread and paused time: the clock moves only once every task is
//! parked, so broken code fails fast instead of hanging.

use std::sync::Arc;
use std::time::Duration;

use bitwire_desktop::call_failure::{CallFailure, Rejection};
use bitwire_desktop::session::{Held, OnClient, Slot};
use bw_core::api::{frame_header, frame_len};
use bw_rpc_client::Client;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::oneshot;

pub(crate) const LONG: Duration = Duration::from_secs(3600);

pub(crate) struct Open(pub(crate) Arc<Client>);

impl OnClient for Open {
    fn client(&self) -> &Arc<Client> {
        &self.0
    }
}

/// What a call does with a session that ended: nothing.
pub(crate) async fn dropped(_: Open) {}

/// Marks that a call ended its session.
pub(crate) async fn marked(ended: &std::cell::Cell<bool>) {
    ended.set(true);
}

pub(crate) fn connection() -> (Arc<Client>, DuplexStream) {
    let (client, engine) = tokio::io::duplex(64 * 1024);
    (Arc::new(Client::over(client)), engine)
}

pub(crate) async fn request(engine: &mut DuplexStream) -> Value {
    let mut header = [0; 4];
    engine.read_exact(&mut header).await.expect("read");
    let mut body = vec![0; frame_len(header).expect("frame")];
    engine.read_exact(&mut body).await.expect("read");
    serde_json::from_slice(&body).expect("JSON")
}

pub(crate) async fn answer(engine: &mut DuplexStream, asked: &Value, result: Value) {
    let reply = json!({ "jsonrpc": "2.0", "id": asked["id"], "result": result });
    let bytes = serde_json::to_vec(&reply).expect("JSON");
    engine
        .write_all(&frame_header(bytes.len()).expect("frame"))
        .await
        .expect("write");
    engine.write_all(&bytes).await.expect("write");
}

pub(crate) async fn opened(slot: &Slot<Open>, client: &Arc<Client>) -> u64 {
    let mut held = slot.lock().await;
    held.attempt();
    held.open(Open(Arc::clone(client)), |generation| generation).await
}

#[tokio::test(start_paused = true)]
async fn a_call_waiting_for_its_reply_holds_up_no_later_call() {
    let slot = Slot::default();
    let (client, mut engine) = connection();
    opened(&slot, &client).await;
    let mut slow = Box::pin(slot.call("job.previewNames", json!({}), dropped));
    let not_yet = tokio::time::timeout(LONG, &mut slow).await;
    assert!(
        not_yet.is_err(),
        "the slow call was answered before the engine replied"
    );
    let slow_asked = request(&mut engine).await;

    let fast = slot.call("job.pause", json!({}), dropped);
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
async fn a_call_still_waiting_when_a_new_session_opens_fails_and_leaves_the_new_session_open() {
    let slot = Slot::default();
    let (old, mut old_engine) = connection();
    let (new, _new_engine) = connection();
    opened(&slot, &old).await;
    let ended = std::cell::Cell::new(false);
    let mut waiting = Box::pin(slot.call("job.list", json!({}), |_| marked(&ended)));
    let not_yet = tokio::time::timeout(LONG, &mut waiting).await;
    assert!(not_yet.is_err(), "the call ended before its connection did");
    request(&mut old_engine).await;

    let both = tokio::time::timeout(LONG, async { tokio::join!(opened(&slot, &new), waiting) }).await;

    let (generation, failed) = both.expect("the new session never opened");
    assert_eq!(generation, 2);
    assert!(
        matches!(
            failed,
            Err(Rejection {
                failure: CallFailure::Closed { .. },
                generation: 1
            })
        ),
        "{failed:?}"
    );
    assert!(!ended.get(), "the replacement session was ended");
    let kept = slot.lock().await;
    assert!(kept.as_ref().is_some_and(|open| Arc::ptr_eq(&open.0, &new)));
}

#[tokio::test(start_paused = true)]
async fn a_call_made_while_a_session_opens_waits_for_it_and_is_sent_on_it() {
    let slot = Slot::default();
    let (old, _old_engine) = connection();
    let (new, mut new_engine) = connection();
    opened(&slot, &old).await;
    let mut held = slot.lock().await;
    let mut calling = Box::pin(slot.call("job.pause", json!({}), dropped));
    let not_yet = tokio::time::timeout(LONG, &mut calling).await;
    assert!(not_yet.is_err(), "the call went ahead of the opening session");

    held.attempt();
    let reopened =
        tokio::time::timeout(LONG, held.open(Open(Arc::clone(&new)), |generation| generation)).await;
    drop(held);
    let engine_side = async {
        let asked = request(&mut new_engine).await;
        answer(&mut new_engine, &asked, json!("paused")).await;
    };
    let both = tokio::time::timeout(LONG, async { tokio::join!(calling, engine_side) }).await;

    assert_eq!(
        reopened.expect("the opening waited for the call waiting on it"),
        2
    );
    let (called, ()) = both.expect("the call was not sent on the new session");
    assert_eq!(called.expect("answered"), json!("paused"));
}

#[tokio::test(start_paused = true)]
async fn a_call_whose_connection_breaks_ends_its_own_session() {
    let slot = Slot::default();
    let (client, mut engine) = connection();
    opened(&slot, &client).await;
    let ended = std::cell::Cell::new(false);
    let calling = slot.call("job.list", json!({}), |_| marked(&ended));
    let engine_side = async {
        request(&mut engine).await;
        drop(engine);
    };

    let both = tokio::time::timeout(LONG, async { tokio::join!(calling, engine_side) }).await;

    let (failed, ()) = both.expect("the call never ended");
    assert!(
        matches!(
            failed,
            Err(Rejection {
                failure: CallFailure::Closed { .. },
                generation: 1
            })
        ),
        "{failed:?}"
    );
    assert!(ended.get());
    assert!(slot.lock().await.is_none());
}

type Returned = oneshot::Receiver<Result<Value, Rejection>>;

/// A call on the slot's first session, run as a task of its own, its
/// result sent once it returns; the engine side has read its request.
async fn sent_on_first(slot: &Arc<Slot<Open>>) -> (Returned, DuplexStream) {
    let (old, mut old_engine) = connection();
    opened(slot, &old).await;
    let (result, returned) = oneshot::channel();
    let calling = Arc::clone(slot);
    tokio::spawn(async move {
        drop(result.send(calling.call("job.list", json!({}), dropped).await));
    });
    request(&mut old_engine).await;
    (returned, old_engine)
}

/// Opens a second session in the slot `held` and says what the call had
/// returned when it was announced, and the generation announced.
async fn reopened(
    mut held: Held<'_, Open>,
    mut returned: Returned,
) -> (Option<Result<Value, Rejection>>, u64) {
    let (new, _new_engine) = connection();
    held.attempt();
    let announced = held.open(Open(new), |generation| (returned.try_recv().ok(), generation));
    tokio::time::timeout(LONG, announced)
        .await
        .expect("the new session was never announced")
}

#[tokio::test(start_paused = true)]
async fn a_call_waiting_for_its_reply_fails_with_its_generation_before_a_new_session_is_announced() {
    let slot = Arc::new(Slot::default());
    let (returned, _old_engine) = sent_on_first(&slot).await;

    let (told, generation) = reopened(slot.lock().await, returned).await;

    assert_eq!(generation, 2);
    let told = told.expect("the new session was announced while the call still waited");
    assert!(
        matches!(
            told,
            Err(Rejection {
                failure: CallFailure::Closed { .. },
                generation: 1
            })
        ),
        "{told:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_call_whose_connection_broke_during_a_restart_fails_before_the_new_session_is_announced() {
    let slot = Arc::new(Slot::default());
    let (returned, old_engine) = sent_on_first(&slot).await;
    let mut held = slot.lock().await;
    drop(held.take());
    drop(old_engine);
    tokio::time::sleep(LONG).await;

    let (told, _) = reopened(held, returned).await;

    let told = told.expect("the new session was announced while the call still waited");
    assert!(
        matches!(
            told,
            Err(Rejection {
                failure: CallFailure::Closed { .. },
                generation: 1
            })
        ),
        "{told:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_call_with_no_session_open_fails_with_the_last_generation_opened() {
    let slot = Slot::default();
    let before = slot.call("job.list", json!({}), dropped).await;
    let (client, _engine) = connection();
    opened(&slot, &client).await;
    drop(slot.lock().await.take());

    let after = slot.call("job.list", json!({}), dropped).await;

    let not_connected = |generation| {
        Err(Rejection {
            failure: CallFailure::NotConnected,
            generation,
        })
    };
    assert_eq!(before, not_connected(0));
    assert_eq!(after, not_connected(1));
}
