//! The session's events stream. When it ends alone, with the call
//! connection still open, it is opened again on the same session and the
//! windows are sent `events.resync`, so nothing missed stays missed and the
//! generation goes on; the session ends only when it cannot be opened again
//! or the call connection has closed too (ARCHITECTURE §10.1, A-130).

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_core::api::Request;
use bw_rpc_client::Client;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::Connection;
use crate::{clipboard, crash_reports, link, notify};

/// Each engine notification, as `{ method, params }`.
const ENGINE_EVENT: &str = "engine-event";

/// The waits before each try after the first, which is made at once: those
/// of a window's reconnect.
pub const REOPEN_AFTER: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// What following the events needs of the session.
pub trait EventsLink: Sync {
    /// Passes on a notification, the synthetic `events.resync` included.
    fn deliver(&self, notification: Request);
    /// Opens the events stream again, on the same engine.
    fn reopen(&self) -> impl Future<Output = Result<Client, String>> + Send;
}

/// Passes on the notifications of `events` until the stream cannot be
/// opened again, or `calls`, the session's call connection, has closed too.
pub async fn follow(session: &impl EventsLink, mut events: Client, calls: &Client) {
    loop {
        link::forward(events, |notification| session.deliver(notification)).await;
        let Some(again) = reopened(session, calls).await else {
            return;
        };
        events = again;
        session.deliver(resync());
    }
}

/// The events stream opened again, tried at once and after each wait, until
/// the call connection has closed too.
async fn reopened(session: &impl EventsLink, calls: &Client) -> Option<Client> {
    for wait in std::iter::once(Duration::ZERO).chain(REOPEN_AFTER) {
        tokio::time::sleep(wait).await;
        if calls.is_closed() {
            return None;
        }
        if let Ok(events) = session.reopen().await {
            return Some(events);
        }
    }
    None
}

/// What the windows are told once the stream is open again: events may
/// have been missed while it was not (A-130).
fn resync() -> Request {
    Request {
        jsonrpc: "2.0".into(),
        id: None,
        method: "events.resync".into(),
        params: json!({}),
    }
}

/// The windows and the shell's own followers, as the events reach them.
pub(super) struct Windows<R: Runtime> {
    pub(super) app: AppHandle<R>,
    pub(super) data_dir: PathBuf,
}

impl<R: Runtime> EventsLink for Windows<R> {
    fn deliver(&self, notification: Request) {
        notify::on_engine_event(&self.app, &notification);
        clipboard::on_engine_event(&self.app, &notification);
        crash_reports::on_engine_event(&self.app, &notification);
        drop(self.app.emit(ENGINE_EVENT, notification));
    }

    fn reopen(&self) -> impl Future<Output = Result<Client, String>> + Send {
        link::open_events(&self.data_dir)
    }
}

/// Follows the session's events, then ends the session. Aborted when the
/// session ends first.
pub(super) async fn forward<R: Runtime>(windows: Windows<R>, events: Client, calls: Arc<Client>) {
    follow(&windows, events, &calls).await;
    let connection = windows.app.state::<Connection>();
    super::close(&windows.app, &mut connection.session.lock().await);
}
