//! The system clipboard for the clipboard monitor (FEATURES F-1.2): a change
//! count to look at often, and the text to read only when that moves.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use serde::Serialize;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

/// What a read found.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Read {
    Text { text: String },
    None,
}

/// Whether Bitwire may look at the clipboard.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    Allowed,
    /// The system refuses every look.
    Blocked,
    /// The system shows the clipboard to a focused window only.
    FocusedOnly,
}

/// A number the system moves whenever the clipboard changes.
#[tauri::command]
pub async fn clipboard_change_count() -> Result<i64, String> {
    system::change_count()
}

/// The text on the clipboard. Where the system warns when an app reads it
/// (macOS), only when it says a link is there.
#[tauri::command]
pub async fn clipboard_read() -> Result<Read, String> {
    system::read().await
}

#[tauri::command]
pub async fn clipboard_access() -> Access {
    system::access()
}
