//! The login item: the system starts Bitwire, with `--hidden`, when the
//! person logs in. The item the system holds is the truth: nothing else keeps
//! a copy, so a change made in the system's own settings shows here.

mod app_service;
mod files;
mod program;
mod run_key;
#[cfg(windows)]
mod windows;
mod xdg;

pub use app_service::{
    ALREADY_REGISTERED, AppService, JOB_NOT_FOUND, MainAppService, ServiceError, ServiceStatus,
};
pub use files::SystemFiles;
pub use program::{Running, in_appimage_mount, program};
pub use run_key::{APPROVED_KEY, RUN_KEY, RunKey, RunValues, command};
#[cfg(windows)]
pub use windows::SystemRunValues;
pub use xdg::{AutostartFiles, FILE_NAME, XdgAutostart, autostart_folder, entry, exec};

use serde::Serialize;

/// The argument every login item starts Bitwire with: to the tray, with no
/// window, where a tray can be shown.
pub const HIDDEN: &str = "--hidden";

/// Whether the system starts Bitwire at login.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoginItemState {
    Off,
    On,
    /// macOS holds the item but runs it only once the person allows it in
    /// System Settings → General → Login Items.
    RequiresApproval,
}

/// What a read or a change of the item was doing when it failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Read,
    Write,
    Remove,
    /// Finding the path of Bitwire's own program, which the item names.
    FindProgram,
}

/// Why the item could not be read or changed. A refusal writes nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LoginItemError {
    /// Bitwire runs from an AppImage whose own path the system did not give
    /// (`$APPIMAGE` is unset): the program inside it is gone once it is
    /// unmounted, so no item may name it.
    AppImageUnknown,
    /// The program's path cannot be written into the item as it is: not
    /// UTF-8 in a desktop entry, or holding a line break or a quote.
    UnwritablePath,
    /// This build or system has no login item: on macOS a program outside
    /// an app bundle; on Linux a session with no home folder.
    Unavailable,
    /// The system failed the operation, for its reason.
    Failed { operation: Operation, reason: String },
}

impl LoginItemError {
    pub(crate) fn failed(operation: Operation, reason: &dyn std::fmt::Display) -> Self {
        Self::Failed {
            operation,
            reason: reason.to_string(),
        }
    }
}

/// What an item shows and starts.
#[derive(Clone, Debug)]
pub struct App {
    /// The product name, as the item's name.
    pub name: String,
    /// The program the item starts, or why there is none to name.
    pub program: Result<std::path::PathBuf, LoginItemError>,
}

/// The system's login item for Bitwire.
pub trait LoginItemPort: Send + Sync {
    /// Reads the item from the system.
    fn state(&self) -> Result<LoginItemState, LoginItemError>;

    /// Writes the item, or removes it, then reads it back.
    fn set(&self, is_on: bool) -> Result<LoginItemState, LoginItemError>;
}
