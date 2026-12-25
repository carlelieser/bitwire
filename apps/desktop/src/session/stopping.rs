//! Stopping the engine before its session is given up: a session ends only
//! once its engine was seen to stop, so a live connection's calls are never
//! cancelled (ARCHITECTURE §10.1).

use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use tauri::{AppHandle, Manager, Runtime};

use super::Connection;
use crate::link;

/// A stop's outcome, once the engine has gone or the stop failed.
pub type Stopping<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// Stops the engine of a data folder and waits until it is gone.
pub trait StopEngine: Send + Sync {
    fn stop<'a>(&'a self, data_dir: &'a Path, process: Option<&'a mut dyn link::Owned>) -> Stopping<'a>;
}

/// The stop the app makes: asked first, then made to ([`link::stop_owned`]).
pub struct LinkStop;

impl StopEngine for LinkStop {
    fn stop<'a>(&'a self, data_dir: &'a Path, process: Option<&'a mut dyn link::Owned>) -> Stopping<'a> {
        Box::pin(async move { link::stop_owned(data_dir, &link::engine_binary(), process).await })
    }
}

/// Stops the engine, and waits for the process this shell started, if any,
/// collecting its exit once it ends; a stop that fails keeps that process.
pub(super) async fn stop_engine<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let connection = app.state::<Connection>();
    let data_dir = connection.folders()?.data;
    let mut engine = connection.engine.lock().await.take();
    let owned = engine
        .as_mut()
        .map(|engine| &mut **engine as &mut dyn link::Owned);
    let stopped = connection.stopper.stop(&data_dir, owned).await;
    match (&stopped, engine) {
        (Err(_), engine) => *connection.engine.lock().await = engine,
        // One still running holds no lock: it is not this folder's engine.
        (Ok(()), Some(engine)) => engine.reap(),
        (Ok(()), None) => {}
    }
    stopped
}
