//! The session's events stream ending alone, over in-memory connections:
//! it is opened again on the same session, the windows are resynced, and a
//! call out on the call connection gets its real reply; the session ends
//! only when the stream cannot be opened again or the call connection has
//! closed too (ARCHITECTURE §10.1, A-130).
//!
//! The waits between tries are on a clock that moves only when the test
//! moves it; the scripts' own waits are on paused Tokio time.

use std::future::{Future, ready};
use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bitwire_desktop::logged;
use bitwire_desktop::session::events::{EventsLink, STAYED_UP, follow};
use bw_core::api::{Request, frame_header, frame_len};
use bw_core::ports::ClockPort;
use bw_rpc_client::Client;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::Notify;

use crate::clock::ManualClock;

const LONG: Duration = Duration::from_secs(3600);

/// The session as `follow` sees it: what was delivered, and the streams a
/// reopen gives, last first.
struct Fake {
    delivered: Mutex<Vec<Request>>,
    reopens: Mutex<Vec<Client>>,
    tried: AtomicUsize,
    /// Told of each try.
    trying: Notify,
    clock: ManualClock,
}

impl Fake {
    fn reopening(again: Vec<Client>) -> Self {
        Self {
            delivered: Mutex::default(),
            reopens: Mutex::new(again),
            tried: AtomicUsize::new(0),
            trying: Notify::new(),
            clock: ManualClock::new(),
        }
    }

    fn delivered(&self) -> Vec<String> {
        let delivered = self.delivered.lock().expect("delivered");
        delivered.iter().map(|told| told.method.clone()).collect()
    }

    fn told(&self, method: &str) -> Vec<Value> {
        let delivered = self.delivered.lock().expect("delivered");
        let told = delivered.iter().filter(|told| told.method == method);
        told.map(|told| told.params.clone()).collect()
    }
}

impl EventsLink for Fake {
    fn deliver(&self, notification: Request) {
        self.delivered.lock().expect("delivered").push(notification);
    }

    fn reopen(&self) -> impl Future<Output = Result<Client, String>> + Send {
        self.tried.fetch_add(1, Ordering::SeqCst);
        self.trying.notify_one();
        let next = self.reopens.lock().expect("reopens").pop();
        ready(next.ok_or_else(|| "Bitwire can't reach the engine for updates.".to_owned()))
    }

    fn clock(&self) -> &dyn ClockPort {
        &self.clock
    }
}

/// The lines the shell writes, once `logged` writes here.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn start() -> Self {
        let captured = Self::default();
        logged::write_to(Box::new(captured.clone()));
        captured
    }

    fn lines(&self) -> Vec<String> {
        let bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut written = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        written.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn connection() -> (Client, DuplexStream) {
    let (client, engine) = tokio::io::duplex(64 * 1024);
    (Client::over(client), engine)
}

/// A stream the engine has closed already: it ends as soon as it is read.
fn ended() -> Client {
    connection().0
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
    let fake = Fake::reopening(vec![again]);
    let script = async {
        let engine_side = async {
            let asked = request(&mut call_engine).await;
            drop(events_engine);
            tokio::time::sleep(LONG).await;
            let changed = json!({ "jsonrpc": "2.0", "method": "settings.changed", "params": { "seq": 1 } });
            send(&mut again_engine, &changed).await;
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
    assert_eq!(fake.delivered(), ["events.resync", "settings.changed"]);
}

/// The new stream counts its events from 1, so the windows are told the
/// last one seen is 0, and its first change is newer than that (A-1).
#[tokio::test(start_paused = true)]
async fn the_resync_after_a_reopen_tells_the_windows_the_new_stream_counts_from_the_start() {
    let (calls, _call_engine) = connection();
    let (again, mut again_engine) = connection();
    let fake = Fake::reopening(vec![again]);
    let engine_side = async {
        let changed = json!({ "jsonrpc": "2.0", "method": "settings.changed", "params": { "seq": 1 } });
        send(&mut again_engine, &changed).await;
        tokio::time::sleep(LONG).await;
    };

    tokio::select! {
        () = engine_side => {}
        () = follow(&fake, ended(), &calls) => panic!("the session ended on a fault of its events stream alone"),
    }

    assert_eq!(fake.told("events.resync"), [json!({ "seq": 0 })]);
    assert_eq!(fake.told("settings.changed"), [json!({ "seq": 1 })]);
}

#[tokio::test(start_paused = true)]
async fn an_events_stream_that_cannot_be_opened_again_ends_the_session() {
    let (calls, _call_engine) = connection();
    let fake = Fake::reopening(Vec::new());
    let mut wakes = Vec::new();

    let ended = tokio::time::timeout(
        LONG,
        fake.clock
            .run(follow(&fake, ended(), &calls), |wake| wakes.push(wake)),
    )
    .await;

    assert!(ended.is_ok(), "the session went on with no events stream");
    assert_eq!(fake.tried.load(Ordering::SeqCst), 4);
    assert_eq!(wakes, [secs(1), secs(3), secs(7)]);
    assert_eq!(fake.delivered(), Vec::<String>::new());
}

/// A stream that ends as soon as it opens is opened again on the waits
/// that go on from the last, then the session ends; one that stayed open
/// [`STAYED_UP`] starts them again. Each run of reopens is logged once (A-3).
#[tokio::test(start_paused = true)]
async fn the_waits_between_reopens_go_on_until_a_stream_stays_open() {
    let captured = Captured::start();
    let (calls, _call_engine) = connection();
    let (stays, stays_engine) = connection();
    // Popped last first: one that ends at once, one that stays open, then
    // one that ends at once and no more.
    let fake = Fake::reopening(vec![ended(), stays, ended()]);
    let mut wakes = Vec::new();
    // Open from the second try on, so the clock moves only on the waits
    // of `follow` until then.
    let staying_open = async {
        fake.trying.notified().await;
        fake.trying.notified().await;
        fake.clock.sleep(STAYED_UP).await;
        drop(stays_engine);
        std::future::pending::<()>().await;
    };

    let following = async {
        tokio::select! {
            () = follow(&fake, ended(), &calls) => {}
            () = staying_open => {}
        }
    };
    fake.clock.run(following, |wake| wakes.push(wake)).await;

    let after = secs(1) + STAYED_UP;
    assert_eq!(
        wakes,
        [secs(1), after, after + secs(1), after + secs(3), after + secs(7)]
    );
    assert_eq!(fake.tried.load(Ordering::SeqCst), 6);
    let reopening = "bitwire: the engine's events stream ended; opening it again";
    let gave_up = "bitwire: the engine's events stream can't be opened again; the session ends";
    assert_eq!(captured.lines(), [reopening, reopening, gave_up]);
}

#[tokio::test(start_paused = true)]
async fn an_events_stream_that_ends_with_the_call_connection_ends_the_session_untried() {
    let (calls, mut call_engine) = connection();
    let (again, _again_engine) = connection();
    let fake = Fake::reopening(vec![again]);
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

    let ended = tokio::time::timeout(LONG, follow(&fake, ended(), &calls)).await;

    assert!(
        ended.is_ok(),
        "the session went on with its call connection closed"
    );
    assert_eq!(fake.tried.load(Ordering::SeqCst), 0);
}

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}
