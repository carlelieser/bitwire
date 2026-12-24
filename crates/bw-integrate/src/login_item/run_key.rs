//! Windows: a value of the current user's `Run` key, named for the app,
//! holding the command line. Task Manager's Startup apps page turns an item
//! off with a value of the same name under `StartupApproved\Run`.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;

use super::{App, HIDDEN, LoginItemError, LoginItemPort, LoginItemState, Operation};

/// Under `HKEY_CURRENT_USER`. The NSIS and MSI uninstallers remove the value.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Under `HKEY_CURRENT_USER`: Task Manager's choice for each `Run` value.
pub const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Values under the current user's keys.
pub trait RunValues: Send + Sync {
    /// A string value; `None` when there is no such key or value.
    fn text(&self, key: &str, name: &str) -> io::Result<Option<OsString>>;
    /// A value's bytes; `None` when there is no such key or value.
    fn bytes(&self, key: &str, name: &str) -> io::Result<Option<Vec<u8>>>;
    /// Writes a string value, making its key when missing.
    fn set_text(&self, key: &str, name: &str, data: &OsStr) -> io::Result<()>;
    /// Removes a value; one already gone, or its key, is no failure.
    fn remove(&self, key: &str, name: &str) -> io::Result<()>;
}

/// `"<program>" --hidden`. A Windows path holds no `"`; one that does is
/// refused rather than split.
pub fn command(program: &Path) -> Result<OsString, LoginItemError> {
    if program.to_string_lossy().contains('"') {
        return Err(LoginItemError::UnwritablePath);
    }
    let mut command = OsString::from("\"");
    command.push(program);
    command.push(format!("\" {HIDDEN}"));
    Ok(command)
}

/// Task Manager marks a disabled item with an odd first byte (3), an
/// enabled one with an even one (2).
fn is_turned_off(approval: &[u8]) -> bool {
    approval.first().is_some_and(|first| first & 1 == 1)
}

/// The login item as a `Run` value.
pub struct RunKey<R> {
    values: R,
    app: App,
}

impl<R: RunValues> RunKey<R> {
    pub fn new(values: R, app: App) -> Self {
        Self { values, app }
    }

    fn name(&self) -> &str {
        &self.app.name
    }

    fn write(&self) -> Result<(), LoginItemError> {
        let command = command(&self.app.program.clone()?)?;
        let failed = |error: io::Error| LoginItemError::failed(Operation::Write, &error);
        self.values
            .set_text(RUN_KEY, self.name(), &command)
            .map_err(failed)?;
        // The person asked for it here: Task Manager's earlier "disabled" no longer holds.
        self.values.remove(APPROVED_KEY, self.name()).map_err(failed)
    }

    fn remove(&self) -> Result<(), LoginItemError> {
        let failed = |error: io::Error| LoginItemError::failed(Operation::Remove, &error);
        self.values.remove(RUN_KEY, self.name()).map_err(failed)?;
        self.values.remove(APPROVED_KEY, self.name()).map_err(failed)
    }
}

impl<R: RunValues> LoginItemPort for RunKey<R> {
    fn state(&self) -> Result<LoginItemState, LoginItemError> {
        let failed = |error: io::Error| LoginItemError::failed(Operation::Read, &error);
        if self.values.text(RUN_KEY, self.name()).map_err(failed)?.is_none() {
            return Ok(LoginItemState::Off);
        }
        let approval = self.values.bytes(APPROVED_KEY, self.name()).map_err(failed)?;
        let is_off = approval.is_some_and(|approval| is_turned_off(&approval));
        Ok(if is_off {
            LoginItemState::Off
        } else {
            LoginItemState::On
        })
    }

    fn set(&self, is_on: bool) -> Result<LoginItemState, LoginItemError> {
        if is_on {
            self.write()?
        } else {
            self.remove()?
        }
        self.state()
    }
}
