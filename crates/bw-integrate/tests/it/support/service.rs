use std::sync::{Arc, Mutex};

use bw_integrate::login_item::{AgentService, ServiceError, ServiceStatus};

#[derive(Debug)]
struct State {
    status: ServiceStatus,
    /// What `register` makes the status, or the error it fails with.
    registered: Result<ServiceStatus, ServiceError>,
    unregister_error: Option<ServiceError>,
    calls: Vec<&'static str>,
}

/// The bundled agent's service as macOS would answer; a clone shares it.
/// Nothing here reaches the real Service Management.
#[derive(Clone)]
pub struct FakeService {
    state: Arc<Mutex<State>>,
}

impl FakeService {
    pub fn new(status: ServiceStatus) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                status,
                registered: Ok(ServiceStatus::Enabled),
                unregister_error: None,
                calls: Vec::new(),
            })),
        }
    }

    /// `register` leaves the service in this status, or fails.
    pub fn registering(self, registered: Result<ServiceStatus, ServiceError>) -> Self {
        self.state().registered = registered;
        self
    }

    pub fn unregistering_fails(self, error: ServiceError) -> Self {
        self.state().unregister_error = Some(error);
        self
    }

    pub fn calls(&self) -> Vec<&'static str> {
        self.state().calls.clone()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("the service")
    }
}

impl AgentService for FakeService {
    fn status(&self) -> ServiceStatus {
        self.state().status
    }

    fn register(&self) -> Result<(), ServiceError> {
        let mut state = self.state();
        state.calls.push("register");
        let status = state.registered.clone()?;
        state.status = status;
        Ok(())
    }

    fn unregister(&self) -> Result<(), ServiceError> {
        let mut state = self.state();
        state.calls.push("unregister");
        state.status = ServiceStatus::NotRegistered;
        state.unregister_error.clone().map_or(Ok(()), Err)
    }

    fn open_login_items(&self) {
        self.state().calls.push("open_login_items");
    }
}
