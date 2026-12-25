//! The session's events stream ending alone, over in-memory connections:
//! it is opened again on the same session, the windows are resynced, and a
//! call out on the call connection gets its real reply; the session ends
//! only when the stream cannot be opened again or the call connection has
//! closed too (ARCHITECTURE §10.1, A-130).
//!
//! One thread and paused time: the clock moves only once every task is
//! parked, so the waits between tries pass at once.

use std::future::{Future, ready};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bitwire_desktop::session::events::{EventsLink, follow};
use bw_core::api::{Request, frame_header, frame_len};
use bw_rpc_client::Client;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const LONG: Duration = Duration::from_secs(3600);

/// The session as `follow` sees it: what was delivered, and the streams a
/// reopen gives, last first.
#[derive(Default)]
struct Fake {
    delivered: Mutex<Vec<String>>,
    reopens: Mutex<Vec<Client>>,
    tried: AtomicUsize,
}

impl Fake {
    fn reopening(again: Client) -> Self {
        Self {
            reopens: Mutex::new(vec![again]),
            ..Self::default()
        }
    }

    fn delivered(&self) -> Vec<String> {
        self.delivered.lock().expect("delivered").clone()
    }
}

impl EventsLink for Fake {
    fn deliver(&self, notification: Request) {
        self.delivered
            .lock()
            .expect("delivered")
            .push(notification.method);
    }

    fn reopen(&self) -> impl Future<Output = Result<Client, String>> + Send {
        self.tried.fetch_add(1, Ordering::SeqCst);
        let next = self.reopens.lock().expect("reopens").pop();
        ready(next.ok_or_else(|| "Bitwire can't reach the engine for updates.".to_owned()))
    }
}

fn connection() -> (Client, DuplexStream) {
    let (client, engine) = tokio::io::duplex(64 * 1024);
    (Client::over(client), engine)
}

async fn send(engine: &mut DuplexStream, message: &Value) {
    let bytes = serde_json::to_vec(message).expect("JSON");
    engine
        .write_all(&frame_header(bytes.len()).expect("frame"))
        .await
        .expect("write");
    engine.write_all(&bytes).await.expect("write");
}

async fn request(engine: &mut DuplexStream) -> Value {
    let mut header = [0; 4];
    engine.read_exact(&mut header).await.expect("read");
    let mut body = vec![0; frame_len(header).expect("frame")];
    engine.read_exact(&mut body).await.expect("read");
    serde_json::from_slice(&body).expect("JSON")
}

#[tokio::test(start_paused = true)]
async fn an_events_stream_that_ends_alone_is_opened_again_and_resynced_while_a_call_gets_its_reply() {
    let (calls, mut call_engine) = connection();
    let (events, events_engine) = connection();
    let (again, mut again_engine) = connection();
    let fake = Fake::reopening(again);
    let script = async {
        let engine_side = async {
            let asked = request(&mut call_engine).await;
            drop(events_engine);
            tokio::time::sleep(LONG).await;
            send(
                &mut again_engine,
                &json!({ "jsonrpc": "2.0", "method": "job.state", "params": {} }),
            )
            .await;
            tokio::time::sleep(LONG).await;
            send(
                &mut call_engine,
                &json!({ "jsonrpc": "2.0", "id": asked["id"], "result": "probed" }),
            )
            .await;
        };
        tokio::join!(calls.call("job.probe", json!({})), engine_side).0
    };

    let reply = tokio::select! {
        reply = script => reply,
        () = follow(&fake, events, &calls) => panic!("the session ended on a fault of its events stream alone"),
    };

    assert_eq!(reply.expect("answered"), json!("probed"));
    assert_eq!(fake.delivered(), ["events.resync", "job.state"]);
}

#[tokio::test(start_paused = true)]
async fn an_events_stream_that_cannot_be_opened_again_ends_the_session() {
    let (calls, _call_engine) = connection();
    let (events, events_engine) = connection();
    let fake = Fake::default();
    drop(events_engine);

    let ended = tokio::time::timeout(LONG, follow(&fake, events, &calls)).await;

    assert!(ended.is_ok(), "the session went on with no events stream");
    assert_eq!(fake.tried.load(Ordering::SeqCst), 4);
    assert_eq!(fake.delivered(), Vec::<String>::new());
}

#[tokio::test(start_paused = true)]
async fn an_events_stream_that_ends_with_the_call_connection_ends_the_session_untried() {
    let (calls, mut call_engine) = connection();
    let (events, events_engine) = connection();
    let (again, _again_engine) = connection();
    let fake = Fake::reopening(again);
    // The engine takes a call, then closes the call connection: the call
    // fails only once the client has read the close.
    let closing = async {
        request(&mut call_engine).await;
        drop(call_engine);
    };
    let (lost, ()) = tokio::join!(calls.call("job.probe", json!({})), closing);
    assert!(
        lost.is_err() && calls.is_closed(),
        "the call connection is still open"
    );
    drop(events_engine);

    let ended = tokio::time::timeout(LONG, follow(&fake, events, &calls)).await;

    assert!(
        ended.is_ok(),
        "the session went on with its call connection closed"
    );
    assert_eq!(fake.tried.load(Ordering::SeqCst), 0);
}
