//! The login item: the system starts Bitwire, with `--hidden`, when the
//! person logs in. The item the system holds is the truth: its status is
//! read each time it is asked for and never stored, so a change made in the
//! system's own settings shows here.

mod files;
mod launch_agent;
mod program;
mod run_key;
#[cfg(windows)]
mod windows;
mod xdg;

pub use files::SystemFiles;
pub use launch_agent::{AgentService, LaunchAgent, ServiceError, ServiceStatus};
#[cfg(unix)]
pub use program::is_runnable_by;
pub use program::{Running, in_appimage_mount, is_runnable, program};
pub use run_key::{
    APPROVED_KEY, NOT_FOUND, RUN_KEY, RunKey, RunValues, absent_as_none, command, command_target,
};
#[cfg(windows)]
pub use windows::SystemRunValues;
pub use xdg::{AutostartFiles, XdgAutostart, autostart_folder, entry, exec, exec_target};

use std::io;
use std::path::{Path, PathBuf};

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
    NeedsApproval,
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
    /// This build or system has no login item: on macOS, until the launch
    /// agent's binding lands; on Linux a session with no home folder.
    Unavailable,
    /// Windows: the item is written, but Windows refused to clear Task
    /// Manager's "disabled" mark for it (a policy, say), so the item stays
    /// off until the person turns it on in Task Manager.
    KeptOff,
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

/// The names an item goes by. A debug build has its own, so it never takes
/// over the installed app's item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    /// Where a name shows: the entry's `Name`, the `Run` value's name.
    pub shown: String,
    /// The autostart entry's file name.
    pub file: String,
}

impl Names {
    /// `product` is the product name, `Bitwire`.
    pub fn of(product: &str, is_debug: bool) -> Self {
        let file = product.to_lowercase();
        if is_debug {
            Self {
                shown: format!("{product} (dev)"),
                file: format!("{file}-dev.desktop"),
            }
        } else {
            Self {
                shown: product.to_owned(),
                file: format!("{file}.desktop"),
            }
        }
    }
}

/// What an item shows and starts.
#[derive(Clone, Debug)]
pub struct App {
    pub names: Names,
    /// The program the item starts, or why there is none to name.
    pub program: Result<PathBuf, LoginItemError>,
}

/// What a start did with an item that is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refreshed {
    /// Off, naming this program, or naming nothing this can read.
    Kept,
    /// Its program no longer existed, so it now names this one.
    Rewritten,
    /// It names another copy of Bitwire that exists, which stays the
    /// person's item: a stray copy started once must not take it over.
    OtherCopy,
}

/// The system's login item for Bitwire.
pub trait LoginItemPort: Send + Sync {
    /// Reads the item from the system, each time.
    fn status(&self) -> Result<LoginItemState, LoginItemError>;

    /// Writes the item, or removes it, then reads it back.
    fn set(&self, is_on: bool) -> Result<LoginItemState, LoginItemError>;

    /// At start: rewrites an item that is on only when `exists` answers
    /// that the program it names is gone, `Ok(false)`; an error keeps it.
    fn refresh(&self, exists: &dyn Fn(&Path) -> io::Result<bool>) -> Result<Refreshed, LoginItemError>;

    /// Opens the system's own settings for login items, where it has them.
    fn open_settings(&self) -> Result<(), LoginItemError>;
}

/// What a start does with an item that is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    Keep,
    Rewrite,
    OtherCopy,
}

impl Naming {
    /// Carries the decision out, writing the item through `rewrite`.
    pub(crate) fn apply(
        self,
        rewrite: impl FnOnce() -> Result<(), LoginItemError>,
    ) -> Result<Refreshed, LoginItemError> {
        match self {
            Self::Keep => Ok(Refreshed::Kept),
            Self::OtherCopy => Ok(Refreshed::OtherCopy),
            Self::Rewrite => rewrite().map(|()| Refreshed::Rewritten),
        }
    }
}

/// The decision for an item that is on and names `target`: rewritten only
/// when `exists` answers that it is gone. One it cannot tell of (a stat
/// error) is kept, as is one naming nothing this can read.
pub(crate) fn refresh_naming(
    target: Option<PathBuf>,
    app: &App,
    exists: &dyn Fn(&Path) -> io::Result<bool>,
) -> Naming {
    let Some(target) = target else {
        return Naming::Keep;
    };
    match exists(&target) {
        Ok(false) => return Naming::Rewrite,
        Err(_) => return Naming::Keep,
        Ok(true) => {}
    }
    let is_this_program = app.program.as_deref().is_ok_and(|program| program == target);
    if is_this_program {
        Naming::Keep
    } else {
        Naming::OtherCopy
    }
}
