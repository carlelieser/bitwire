//! A call connection whose reader has ended on a bad frame is closed: the
//! session it served ends, as for a broken connection, and later calls are
//! not failed with the stale fault. A bad reply the reader survives, and an
//! engine's refusal, leave the session open (#460).
//!
//! One thread and paused time, as in `session_calls`.

use std::cell::Cell;

use bitwire_desktop::call_failure::{CallFailure, Rejection};
use bitwire_desktop::session::Slot;
use bw_core::api::frame_header;
use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, DuplexStream};

use crate::session_calls::{LONG, Open, answer, connection, dropped, marked, opened, request};

/// Writes a frame whose body is not JSON: the client's reader ends on it.
async fn bad_frame(engine: &mut DuplexStream) {
    let body = b"not json";
    engine
        .write_all(&frame_header(body.len()).expect("frame"))
        .await
        .expect("write");
    engine.write_all(body).await.expect("write");
}

async fn reply(engine: &mut DuplexStream, reply: Value) {
    let bytes = serde_json::to_vec(&reply).expect("JSON");
    engine
        .write_all(&frame_header(bytes.len()).expect("frame"))
        .await
        .expect("write");
    engine.write_all(&bytes).await.expect("write");
}

/// Calls `job.list` on `slot`, the engine side answering with `reply` once
/// it has read the request; `ended` is set if the session was ended.
async fn called_with(
    slot: &Slot<Open>,
    engine: &mut DuplexStream,
    reply_with: impl AsyncFnOnce(&mut DuplexStream, Value),
    ended: &Cell<bool>,
) -> Result<Value, Rejection> {
    let calling = slot.call("job.list", json!({}), |_| marked(ended));
    let engine_side = async {
        let asked = request(engine).await;
        reply_with(engine, asked).await;
    };
    let both = tokio::time::timeout(LONG, async { tokio::join!(calling, engine_side) }).await;
    both.expect("the call never ended").0
}

#[tokio::test(start_paused = true)]
async fn a_bad_frame_on_the_call_connection_ends_its_session() {
    let slot = Slot::default();
    let (client, mut engine) = connection();
    opened(&slot, &client).await;
    let ended = Cell::new(false);

    let failed = called_with(
        &slot,
        &mut engine,
        async |engine: &mut DuplexStream, _: Value| bad_frame(engine).await,
        &ended,
    )
    .await;

    assert!(
        matches!(
            failed,
            Err(Rejection {
                failure: CallFailure::BadReply { .. },
                generation: 1
            })
        ),
        "{failed:?}"
    );
    assert!(ended.get(), "the session kept a client whose reader had ended");
    assert!(slot.lock().await.is_none());
    let later = slot.call("job.list", json!({}), dropped).await;
    assert_eq!(
        later,
        Err(Rejection {
            failure: CallFailure::NotConnected,
            generation: 1
        }),
        "a later call failed with the stale fault"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refusal_from_the_engine_keeps_the_session() {
    let slot = Slot::default();
    let (client, mut engine) = connection();
    opened(&slot, &client).await;
    let ended = Cell::new(false);
    let refuse = async |engine: &mut DuplexStream, asked: Value| {
        let error = json!({ "code": -32000, "message": "no such job" });
        reply(
            engine,
            json!({ "jsonrpc": "2.0", "id": asked["id"], "error": error }),
        )
        .await;
    };

    let refused = called_with(&slot, &mut engine, refuse, &ended).await;

    assert!(
        matches!(
            refused,
            Err(Rejection {
                failure: CallFailure::Engine { .. },
                generation: 1
            })
        ),
        "{refused:?}"
    );
    assert!(!ended.get(), "a refusal ended the session");
    let answered =
        async |engine: &mut DuplexStream, asked: Value| answer(engine, &asked, json!("listed")).await;
    let later = called_with(&slot, &mut engine, answered, &ended).await;
    assert_eq!(later.expect("the session stayed open"), json!("listed"));
}

#[tokio::test(start_paused = true)]
async fn a_reply_with_neither_result_nor_error_keeps_the_session() {
    let slot = Slot::default();
    let (client, mut engine) = connection();
    opened(&slot, &client).await;
    let ended = Cell::new(false);
    let empty = async |engine: &mut DuplexStream, asked: Value| {
        reply(engine, json!({ "jsonrpc": "2.0", "id": asked["id"] })).await;
    };

    let bad = called_with(&slot, &mut engine, empty, &ended).await;

    assert!(
        matches!(
            bad,
            Err(Rejection {
                failure: CallFailure::BadReply { .. },
                ..
            })
        ),
        "{bad:?}"
    );
    assert!(!ended.get(), "a reply the reader read ended the session");
    let answered =
        async |engine: &mut DuplexStream, asked: Value| answer(engine, &asked, json!("listed")).await;
    let later = called_with(&slot, &mut engine, answered, &ended).await;
    assert_eq!(later.expect("the session stayed open"), json!("listed"));
}
