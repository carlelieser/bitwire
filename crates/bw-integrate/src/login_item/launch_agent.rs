//! macOS: the bundled plist names the program with `--hidden`, so a login
//! start keeps the window hidden.

use std::fmt;
use std::io;
use std::path::Path;

use super::{LoginItemError, LoginItemPort, LoginItemState, Operation, Refreshed};

const JOB_NOT_FOUND: isize = 6;
const ALREADY_REGISTERED: isize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStatus {
    NotRegistered,
    Enabled,
    /// What a person's turning the item off in Login Items gives, too.
    RequiresApproval,
    NotFound,
    Other(isize),
}

impl ServiceStatus {
    pub fn from_raw(raw: isize) -> Self {
        match raw {
            0 => Self::NotRegistered,
            1 => Self::Enabled,
            2 => Self::RequiresApproval,
            3 => Self::NotFound,
            other => Self::Other(other),
        }
    }
}

/// Domain and code only, so no reason can name the bundle's path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceError {
    pub domain: String,
    pub code: isize,
}

impl fmt::Display for ServiceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.domain, self.code)
    }
}

pub trait AgentService: Send + Sync {
    fn status(&self) -> ServiceStatus;
    fn register(&self) -> Result<(), ServiceError>;
    fn unregister(&self) -> Result<(), ServiceError>;
    fn open_login_items(&self);
}

pub struct LaunchAgent<S> {
    service: S,
}

impl<S: AgentService> LaunchAgent<S> {
    pub fn new(service: S) -> Self {
        Self { service }
    }
}

fn settled(
    result: Result<(), ServiceError>,
    already: isize,
    operation: Operation,
) -> Result<(), LoginItemError> {
    match result {
        Err(error) if error.code != already => Err(LoginItemError::failed(operation, &error)),
        _ => Ok(()),
    }
}

impl<S: AgentService> LoginItemPort for LaunchAgent<S> {
    fn status(&self) -> Result<LoginItemState, LoginItemError> {
        match self.service.status() {
            ServiceStatus::NotRegistered | ServiceStatus::NotFound => Ok(LoginItemState::Off),
            ServiceStatus::Enabled => Ok(LoginItemState::On),
            ServiceStatus::RequiresApproval => Ok(LoginItemState::NeedsApproval),
            ServiceStatus::Other(raw) => Err(LoginItemError::failed(
                Operation::Read,
                &format!("unknown status {raw}"),
            )),
        }
    }

    /// Turning it on registers whatever the status, so a person who turned
    /// it off in Login Items is asked again.
    fn set(&self, is_on: bool) -> Result<LoginItemState, LoginItemError> {
        if is_on {
            settled(self.service.register(), ALREADY_REGISTERED, Operation::Write)?;
        } else {
            settled(self.service.unregister(), JOB_NOT_FOUND, Operation::Remove)?;
        }
        self.status()
    }

    /// The plist names the program relative to the bundle, so a moved app
    /// leaves nothing to rewrite.
    fn refresh(&self, _exists: &dyn Fn(&Path) -> io::Result<bool>) -> Result<Refreshed, LoginItemError> {
        Ok(Refreshed::Kept)
    }

    fn open_settings(&self) -> Result<(), LoginItemError> {
        self.service.open_login_items();
        Ok(())
    }
}
