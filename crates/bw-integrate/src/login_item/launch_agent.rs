//! macOS: a launch agent bundled with the app, registered through
//! `SMAppService.agent(plistName:)` (macOS 13 and later). Its plist names
//! the program inside the bundle with `--hidden`, so a login start keeps
//! the window hidden. The binding itself lands in a later change; this is
//! its decision logic, over the service's calls.

use std::fmt;
use std::io;
use std::path::Path;

use super::{LoginItemError, LoginItemPort, LoginItemState, Operation, Refreshed};

/// `kSMErrorJobNotFound` (`SMErrors.h`): unregistering an item that is not
/// registered.
const JOB_NOT_FOUND: isize = 6;
/// `kSMErrorAlreadyRegistered` (`SMErrors.h`): registering an item that
/// already is.
const ALREADY_REGISTERED: isize = 12;

/// `SMAppServiceStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStatus {
    NotRegistered,
    Enabled,
    /// What a person's turning the item off in Login Items gives, too.
    RequiresApproval,
    /// No such service: no plist of that name in the bundle.
    NotFound,
    /// A value macOS 13's header does not name.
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

/// A Service Management error: the `NSError`'s domain and code, and
/// nothing else, so no reason can name the bundle's path (A-150).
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

/// The bundled agent's service, and the system's Login Items page.
pub trait AgentService: Send + Sync {
    fn status(&self) -> ServiceStatus;
    fn register(&self) -> Result<(), ServiceError>;
    fn unregister(&self) -> Result<(), ServiceError>;
    /// `SMAppService.openSystemSettingsLoginItems()`.
    fn open_login_items(&self);
}

/// The login item as the bundled launch agent.
pub struct LaunchAgent<S> {
    service: S,
}

impl<S: AgentService> LaunchAgent<S> {
    pub fn new(service: S) -> Self {
        Self { service }
    }
}

/// A change that finds it already made is no failure.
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
