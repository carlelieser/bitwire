//! The events stream: reopened with `events.resync` when it ends alone, so
//! the session ends only if it can't be (ARCHITECTURE §10.1).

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

const ENGINE_EVENT: &str = "engine-event";

/// Carried across reopens, so a stream that ends as soon as it opens backs off.
const WAITS: [Duration; 4] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// A stream open this long resets the waits.
pub const STAYED_UP: Duration = Duration::from_secs(30);

const REOPENING: &str = "the engine's events stream ended; opening it again";
const GAVE_UP: &str = "the engine's events stream can't be opened again; the session ends";

pub trait EventsLink: Sync {
    fn deliver(&self, notification: Request);
    fn reopen(&self) -> impl Future<Output = Result<Client, String>> + Send;
    fn clock(&self) -> &dyn ClockPort;
}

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

/// Events may have been missed meanwhile; the new stream counts from 1, so seq is 0.
fn resync() -> Request {
    Request {
        jsonrpc: "2.0".into(),
        id: None,
        method: "events.resync".into(),
        params: json!({ "seq": 0 }),
    }
}

pub struct Windows<R: Runtime> {
    app: AppHandle<R>,
    data_dir: PathBuf,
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

    pub async fn reread(&self) -> bool {
        let rereading = self.rereading().take();
        match rereading {
            Some(rereading) => rereading.await.is_ok(),
            None => false,
        }
    }

    /// Settings changes missed while the stream was down are read again.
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

/// Aborted when the session ends first.
pub(super) async fn forward<R: Runtime>(windows: Windows<R>, events: Client, calls: Arc<Client>) {
    follow(&windows, events, &calls).await;
    let connection = windows.app.state::<Connection>();
    let mut session = connection.session.lock().await;
    if let Some(broken) = session.take() {
        super::ended(&windows.app, broken).await;
    }
}
