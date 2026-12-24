//! macOS: `SMAppService.mainApp`, the app itself as a login item (macOS 13
//! and later). The system starts the app with no arguments, and removes the
//! item with the app.

use super::{LoginItemError, LoginItemPort, LoginItemState, Operation};

/// `kSMErrorJobNotFound`: unregistering an item that is not registered.
pub const JOB_NOT_FOUND: isize = 6;
/// `kSMErrorAlreadyRegistered`: registering an item that already is.
pub const ALREADY_REGISTERED: isize = 12;

/// `SMAppServiceStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStatus {
    NotRegistered,
    Enabled,
    RequiresApproval,
    /// No such service: the program is not in an app bundle.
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

/// A Service Management error: its code and its description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceError {
    pub code: isize,
    pub reason: String,
}

/// The main app's service.
pub trait AppService: Send + Sync {
    fn status(&self) -> ServiceStatus;
    fn register(&self) -> Result<(), ServiceError>;
    fn unregister(&self) -> Result<(), ServiceError>;
}

/// The login item as the main app's service.
pub struct MainAppService<S> {
    service: S,
}

impl<S: AppService> MainAppService<S> {
    pub fn new(service: S) -> Self {
        Self { service }
    }

    fn register(&self) -> Result<(), LoginItemError> {
        // Nothing to register outside an app bundle: say so, and try nothing.
        self.state()?;
        let registered = self.service.register();
        settled(registered, ALREADY_REGISTERED, Operation::Write)
    }

    fn unregister(&self) -> Result<(), LoginItemError> {
        let unregistered = self.service.unregister();
        settled(unregistered, JOB_NOT_FOUND, Operation::Remove)
    }
}

/// A change that finds it already made is no failure.
fn settled(
    result: Result<(), ServiceError>,
    already: isize,
    operation: Operation,
) -> Result<(), LoginItemError> {
    match result {
        Err(error) if error.code != already => Err(LoginItemError::failed(operation, &error.reason)),
        _ => Ok(()),
    }
}

impl<S: AppService> LoginItemPort for MainAppService<S> {
    fn state(&self) -> Result<LoginItemState, LoginItemError> {
        match self.service.status() {
            ServiceStatus::NotRegistered => Ok(LoginItemState::Off),
            ServiceStatus::Enabled => Ok(LoginItemState::On),
            ServiceStatus::RequiresApproval => Ok(LoginItemState::RequiresApproval),
            ServiceStatus::NotFound => Err(LoginItemError::Unavailable),
            ServiceStatus::Other(raw) => Err(LoginItemError::failed(
                Operation::Read,
                &format!("unknown status {raw}"),
            )),
        }
    }

    fn set(&self, is_on: bool) -> Result<LoginItemState, LoginItemError> {
        if is_on {
            self.register()?
        } else {
            self.unregister()?
        }
        self.state()
    }
}
