//! What happened to the session, told to every window.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::link::{EngineInfo, Failure};
use crate::tray::{Tray, face::Link};

/// A [`Change`] of the session, told to every window.
const ENGINE_STATE: &str = "engine-state";

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum Change {
    Connected {
        info: EngineInfo,
    },
    Restarting,
    Stopped,
    Failed {
        #[serde(flatten)]
        failure: Failure,
    },
}

pub(super) fn announce<R: Runtime>(app: &AppHandle<R>, change: Change) {
    app.state::<Tray>().set_link(match change {
        Change::Connected { .. } => Link::Connected,
        Change::Restarting => Link::Restarting,
        Change::Stopped | Change::Failed { .. } => Link::Stopped,
    });
    // An emit fails only when no window is left to hear it.
    drop(app.emit(ENGINE_STATE, change));
}
