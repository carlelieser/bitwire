//! Windows: a value of the current user's `Run` key, named for the app,
//! holding the command line. Task Manager's Startup apps page turns an item
//! off with a value of the same name under `StartupApproved\Run`.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use super::{
    App, HIDDEN, LoginItemError, LoginItemPort, LoginItemState, Operation, Refreshed, refresh_naming,
};

/// Under `HKEY_CURRENT_USER`. The NSIS and MSI uninstallers remove the value.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Under `HKEY_CURRENT_USER`: Task Manager's choice for each `Run` value.
pub const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)`, 0x80070002: no such key or
/// value. Every other error is an error.
pub const NOT_FOUND: i32 = i32::from_be_bytes([0x80, 0x07, 0x00, 0x02]);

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

/// A registry call's answer, with "no such key or value" ([`NOT_FOUND`], by
/// the error's `code`) as `None`.
pub fn absent_as_none<T, E>(result: Result<T, E>, code: impl Fn(&E) -> i32) -> Result<Option<T>, E> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if code(&error) == NOT_FOUND => Ok(None),
        Err(error) => Err(error),
    }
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

/// The program a `Run` value starts, when it is quoted as [`command`]
/// quotes it; `None` for any other form, which nothing here rewrites.
pub fn command_target(command: &OsStr) -> Option<PathBuf> {
    let (program, _) = command.to_str()?.strip_prefix('"')?.split_once('"')?;
    Some(PathBuf::from(program))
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
        &self.app.names.shown
    }

    /// Writes the value, then clears Task Manager's mark, if there is one:
    /// the person asked for it here. A refused clear answers `KeptOff` only
    /// when the item then reads off; the value stays, so Task Manager still
    /// lists the item for the person to turn on.
    fn write(&self) -> Result<(), LoginItemError> {
        let command = command(&self.app.program.clone()?)?;
        self.values
            .set_text(RUN_KEY, self.name(), &command)
            .map_err(|error| LoginItemError::failed(Operation::Write, &error))?;
        let is_cleared = self.mark()?.is_none() || self.values.remove(APPROVED_KEY, self.name()).is_ok();
        if is_cleared || self.status()? != LoginItemState::Off {
            return Ok(());
        }
        Err(LoginItemError::KeptOff)
    }

    /// Removes the value, then Task Manager's mark, if there is one. With the
    /// value gone the item is off, so a mark Windows keeps changes nothing.
    fn remove(&self) -> Result<(), LoginItemError> {
        self.values
            .remove(RUN_KEY, self.name())
            .map_err(|error| LoginItemError::failed(Operation::Remove, &error))?;
        if matches!(self.mark(), Ok(Some(_))) {
            drop(self.values.remove(APPROVED_KEY, self.name()));
        }
        Ok(())
    }

    /// Task Manager's mark for the item, when it has one.
    fn mark(&self) -> Result<Option<Vec<u8>>, LoginItemError> {
        self.values
            .bytes(APPROVED_KEY, self.name())
            .map_err(|error| LoginItemError::failed(Operation::Read, &error))
    }

    fn command(&self) -> Result<Option<OsString>, LoginItemError> {
        self.values
            .text(RUN_KEY, self.name())
            .map_err(|error| LoginItemError::failed(Operation::Read, &error))
    }
}

impl<R: RunValues> LoginItemPort for RunKey<R> {
    fn status(&self) -> Result<LoginItemState, LoginItemError> {
        if self.command()?.is_none() {
            return Ok(LoginItemState::Off);
        }
        let is_off = self.mark()?.is_some_and(|approval| is_turned_off(&approval));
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
        self.status()
    }

    fn refresh(&self, exists: &dyn Fn(&Path) -> io::Result<bool>) -> Result<Refreshed, LoginItemError> {
        if self.status()? != LoginItemState::On {
            return Ok(Refreshed::Kept);
        }
        let target = self.command()?.as_deref().and_then(command_target);
        refresh_naming(target, &self.app, exists).apply(|| self.write())
    }

    /// Windows has no settings page that only lists login items to open.
    fn open_settings(&self) -> Result<(), LoginItemError> {
        Err(LoginItemError::Unavailable)
    }
}
