//! What happened to the session, told to every window.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::link::{EngineInfo, Failure};
use crate::tray::{Tray, face::Link};

/// A [`Change`] of the session, told to every window.
const ENGINE_STATE: &str = "engine-state";

/// What a window is told of the open session: the engine's hello, and the
/// connection's generation (ARCHITECTURE §10.1).
#[derive(Clone, Serialize)]
pub struct SessionInfo {
    #[serde(flatten)]
    pub info: EngineInfo,
    pub generation: u64,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum Change {
    Connected {
        info: SessionInfo,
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
