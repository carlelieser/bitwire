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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Change, SessionInfo};
    use crate::link::EngineInfo;

    fn joined() -> SessionInfo {
        SessionInfo {
            info: EngineInfo {
                engine: "0.1.0".to_owned(),
                api_version: 1,
                data_dir: "/data".into(),
                methods: vec!["job.add".to_owned()],
            },
            generation: 2,
        }
    }

    #[test]
    fn a_window_joining_is_told_the_generation_beside_the_engines_hello() {
        let told = serde_json::to_value(joined()).expect("JSON");

        let expected = json!({
            "engine": "0.1.0",
            "apiVersion": 1,
            "dataDir": "/data",
            "methods": ["job.add"],
            "generation": 2,
        });
        assert_eq!(told, expected);
    }

    #[test]
    fn every_window_is_told_the_generation_of_a_new_connection_in_its_info() {
        let told = serde_json::to_value(Change::Connected { info: joined() }).expect("JSON");

        assert_eq!(told["kind"], "connected");
        assert_eq!(told["info"]["generation"], 2);
        assert_eq!(told["info"]["methods"], json!(["job.add"]));
    }
}
