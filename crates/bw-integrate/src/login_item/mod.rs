//! The item the system holds is the truth: its status is read each time and
//! never stored, so a change made in the system's own settings shows here.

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
    APPROVED_KEY, NOT_FOUND, POLICY_KEY, POLICY_VALUE, RUN_KEY, RunKey, RunValues, absent_as_none, command,
    command_target,
};
#[cfg(windows)]
pub use windows::SystemRunValues;
pub use xdg::{AutostartFiles, XdgAutostart, autostart_folder, entry, exec, exec_target};

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

pub const HIDDEN: &str = "--hidden";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoginItemState {
    Off,
    On,
    /// macOS holds the item but runs it only once the person allows it in
    /// System Settings → General → Login Items.
    NeedsApproval,
    /// Windows: the `DisableCurrentUserRun` policy is set, or Task
    /// Manager's mark is present and the key holding it is not writable,
    /// so turning the switch on would be refused.
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Read,
    Write,
    Remove,
    FindProgram,
}

/// A refusal writes nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LoginItemError {
    /// `$APPIMAGE` is unset: the program inside the image is gone once it is
    /// unmounted, so no item may name it.
    AppImageUnknown,
    UnwritablePath,
    Unavailable,
    /// Windows: the item is written, but Windows refused to clear Task
    /// Manager's "disabled" mark for it (a policy, say), so the item stays
    /// off until the person turns it on in Task Manager.
    KeptOff,
    Failed {
        operation: Operation,
        reason: String,
    },
}

impl LoginItemError {
    pub(crate) fn failed(operation: Operation, reason: &dyn std::fmt::Display) -> Self {
        Self::Failed {
            operation,
            reason: reason.to_string(),
        }
    }
}

/// A debug build has its own names, so it never takes over the installed
/// app's item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    pub shown: String,
    pub file: String,
}

impl Names {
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

#[derive(Clone, Debug)]
pub struct App {
    pub names: Names,
    pub program: Result<PathBuf, LoginItemError>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refreshed {
    Kept,
    Rewritten,
    /// A stray copy started once must not take over the person's item.
    OtherCopy,
}

pub trait LoginItemPort: Send + Sync {
    fn status(&self) -> Result<LoginItemState, LoginItemError>;

    fn set(&self, is_on: bool) -> Result<LoginItemState, LoginItemError>;

    fn refresh(&self, exists: &dyn Fn(&Path) -> io::Result<bool>) -> Result<Refreshed, LoginItemError>;

    fn open_settings(&self) -> Result<(), LoginItemError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    Keep,
    Rewrite,
    OtherCopy,
}

impl Naming {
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

/// Rewritten only when `exists` answers that the target is gone; a stat
/// error keeps it.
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
