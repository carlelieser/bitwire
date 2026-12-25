//! Stopping the engine before its session is given up, so a live
//! connection's calls are never cancelled (ARCHITECTURE §10.1).

use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use tauri::{AppHandle, Manager, Runtime};

use super::Connection;
use crate::link;

pub type Stopping<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

pub trait StopEngine: Send + Sync {
    fn stop<'a>(&'a self, data_dir: &'a Path, process: Option<&'a mut dyn link::Owned>) -> Stopping<'a>;
}

pub struct LinkStop;

impl StopEngine for LinkStop {
    fn stop<'a>(&'a self, data_dir: &'a Path, process: Option<&'a mut dyn link::Owned>) -> Stopping<'a> {
        Box::pin(async move { link::stop_owned(data_dir, &link::engine_binary(), process).await })
    }
}

/// A stop that fails keeps the process so its exit is still collected later.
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
