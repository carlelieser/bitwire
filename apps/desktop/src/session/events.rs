//! The session's events stream. When it ends alone, with the call
//! connection still open, it is opened again on the same session and the
//! windows are sent `events.resync`, so nothing missed stays missed and the
//! generation goes on; the session ends only when it cannot be opened again
//! or the call connection has closed too (ARCHITECTURE §10.1, A-130).

use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bw_core::api::Request;
use bw_core::ports::ClockPort;
use bw_rpc_client::Client;
use serde_json::json;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::Connection;
use super::learning::learn_settings;
use crate::link::TokioClock;
use crate::{clipboard, crash_reports, link, logged, notify};

/// Each engine notification, as `{ method, params }`.
const ENGINE_EVENT: &str = "engine-event";

/// The waits before each try to open the stream again, the first at once:
/// those of a window's reconnect. They go on from one reopen to the next,
/// so a stream that ends as soon as it opens is not opened again and again
/// (A-3).
const WAITS: [Duration; 4] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// A stream open this long has ended for a reason of its own: the waits
/// start again from the first.
pub const STAYED_UP: Duration = Duration::from_secs(30);

/// Logged once for each run of reopens, whose waits go on.
const REOPENING: &str = "the engine's events stream ended; opening it again";
const GAVE_UP: &str = "the engine's events stream can't be opened again; the session ends";

/// What following the events needs of the session.
pub trait EventsLink: Sync {
    /// Passes on a notification, the synthetic `events.resync` included.
    fn deliver(&self, notification: Request);
    /// Opens the events stream again, on the same engine.
    fn reopen(&self) -> impl Future<Output = Result<Client, String>> + Send;
    /// What the waits between tries, and a stream's time open, are told by.
    fn clock(&self) -> &dyn ClockPort;
}

/// Passes on the notifications of `events` until the stream cannot be
/// opened again, or `calls`, the session's call connection, has closed too.
pub async fn follow(session: &impl EventsLink, mut events: Client, calls: &Client) {
    let mut tried = 0;
    loop {
        let opened = session.clock().now();
        link::forward(events, |notification| session.deliver(notification)).await;
        if session.clock().now().duration_since(opened) >= STAYED_UP {
            tried = 0;
        }
        let Some(again) = reopened(session, calls, &mut tried).await else {
            return;
        };
        events = again;
        session.deliver(resync());
    }
}

/// The events stream opened again, tried after each wait from the `tried`
/// one, until the call connection has closed too.
async fn reopened(session: &impl EventsLink, calls: &Client, tried: &mut usize) -> Option<Client> {
    while let Some(&wait) = WAITS.get(*tried) {
        session.clock().sleep(wait).await;
        if calls.is_closed() {
            return None;
        }
        if *tried == 0 {
            logged::said(REOPENING);
        }
        *tried += 1;
        if let Ok(events) = session.reopen().await {
            return Some(events);
        }
    }
    logged::said(GAVE_UP);
    None
}

/// What the windows are told once the stream is open again: events may
/// have been missed while it was not (A-130). The new stream counts its
/// events from 1, so the last one seen is 0 (A-1).
fn resync() -> Request {
    Request {
        jsonrpc: "2.0".into(),
        id: None,
        method: "events.resync".into(),
        params: json!({ "seq": 0 }),
    }
}

/// The windows and the shell's own followers, as the events reach them.
pub struct Windows<R: Runtime> {
    app: AppHandle<R>,
    data_dir: PathBuf,
    /// The settings read the last `events.resync` started, if one did.
    rereading: Mutex<Option<JoinHandle<()>>>,
}

impl<R: Runtime> Windows<R> {
    pub fn new(app: AppHandle<R>, data_dir: PathBuf) -> Self {
        Self {
            app,
            data_dir,
            rereading: Mutex::default(),
        }
    }

    /// Waits for the settings read the last `events.resync` started; false
    /// when none did, or it was waited for already.
    pub async fn reread(&self) -> bool {
        let rereading = self.rereading().take();
        match rereading {
            Some(rereading) => rereading.await.is_ok(),
            None => false,
        }
    }

    /// The shell's own followers learned the settings when the session
    /// opened, and hear their changes as events; any they missed, they read
    /// again (A-2). A newer read takes the place of one still out.
    fn read_settings_again(&self) {
        let reading = tauri::async_runtime::spawn(learn_settings(self.app.clone()));
        if let Some(older) = self.rereading().replace(reading) {
            older.abort();
        }
    }

    fn rereading(&self) -> std::sync::MutexGuard<'_, Option<JoinHandle<()>>> {
        self.rereading.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<R: Runtime> Drop for Windows<R> {
    fn drop(&mut self) {
        if let Some(reading) = self.rereading().take() {
            reading.abort();
        }
    }
}

impl<R: Runtime> EventsLink for Windows<R> {
    fn deliver(&self, notification: Request) {
        if notification.method == "events.resync" {
            self.read_settings_again();
        }
        notify::on_engine_event(&self.app, &notification);
        clipboard::on_engine_event(&self.app, &notification);
        crash_reports::on_engine_event(&self.app, &notification);
        drop(self.app.emit(ENGINE_EVENT, notification));
    }

    fn reopen(&self) -> impl Future<Output = Result<Client, String>> + Send {
        link::open_events(&self.data_dir)
    }

    fn clock(&self) -> &dyn ClockPort {
        &TokioClock
    }
}

/// Follows the session's events, then ends the session, which ended by
/// itself. Aborted when the session ends first.
pub(super) async fn forward<R: Runtime>(windows: Windows<R>, events: Client, calls: Arc<Client>) {
    follow(&windows, events, &calls).await;
    let connection = windows.app.state::<Connection>();
    let mut session = connection.session.lock().await;
    if let Some(broken) = session.take() {
        super::ended(&windows.app, broken).await;
    }
}
