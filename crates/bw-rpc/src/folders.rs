//! The download folders a call names, refused when they are on another
//! machine unless an `admin` connection, the app's own window or the CLI,
//! chose them (#511). Settings and queues the person set keep theirs.

use bw_app::Engine;
use bw_core::api::{RpcError, Scope};
use serde_json::Value;

use crate::add::unsupported_at;

/// Each method that takes a download folder: where the folder is in its
/// params, as a JSON pointer and as the refusal's `data.path`.
const FOLDERS: [(&str, &str, &str); 5] = [
    ("job.add", "/options/directory", "options.directory"),
    ("job.previewNames", "/options/directory", "options.directory"),
    ("job.update", "/directory", "directory"),
    ("queue.create", "/directory", "directory"),
    ("queue.update", "/directory", "directory"),
];

/// Refuses, before `method` reads its params, a folder on another machine
/// that a connection narrower than `admin` names.
pub fn check(engine: &Engine, scope: Scope, method: &str, params: &Value) -> Result<(), RpcError> {
    if scope == Scope::Admin {
        return Ok(());
    }
    let named = FOLDERS.iter().filter(|(name, ..)| *name == method);
    for (_, pointer, path) in named {
        let Some(folder) = params.pointer(pointer).and_then(Value::as_str) else {
            continue;
        };
        engine
            .check_local(folder)
            .map_err(|error| unsupported_at(error, path))?;
    }
    Ok(())
}
