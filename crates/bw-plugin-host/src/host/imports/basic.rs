use bw_core::plugin::Capability;

use super::super::bindings::bitwire::plugin::log::{self, Level as WitLevel};
use super::super::bindings::bitwire::plugin::net::{self, ProxyInfo};
use super::super::bindings::bitwire::plugin::{progress, types};
use super::super::state::HostState;
use crate::logs::{Level, cut};

/// Cut before redaction, so redaction works on a bounded string.
const MAX_MESSAGE_BYTES: usize = 8 * 1024;

impl types::Host for HostState {}

impl log::Host for HostState {
    async fn write(&mut self, level: WitLevel, message: String) -> wasmtime::Result<()> {
        let level = match level {
            WitLevel::Trace => Level::Trace,
            WitLevel::Debug => Level::Debug,
            WitLevel::Info => Level::Info,
            WitLevel::Warn => Level::Warn,
            WitLevel::Error => Level::Error,
        };
        self.charge(message.len());
        self.write_log(level, cut(&message, MAX_MESSAGE_BYTES));
        Ok(())
    }
}

impl progress::Host for HostState {
    async fn report(&mut self, _fraction: Option<f32>, _message: Option<String>) -> wasmtime::Result<()> {
        Ok(())
    }

    /// A call in flight cannot be cancelled; a timeout ends it.
    async fn is_cancelled(&mut self) -> wasmtime::Result<bool> {
        Ok(false)
    }
}

impl HostState {
    /// `net` has no error to return, so a refused call traps with the
    /// denial, which the call reports as `capability_denied`.
    fn check_net(&self) -> wasmtime::Result<()> {
        let needed = [Capability::Network, Capability::Sockets];
        self.broker.check_any(&needed).map_err(wasmtime::Error::new)
    }
}

impl net::Host for HostState {
    /// No proxy is passed to plugins: `http` applies the engine's proxy itself.
    async fn proxy_for(&mut self, _url: String) -> wasmtime::Result<Option<ProxyInfo>> {
        self.check_net()?;
        Ok(None)
    }

    async fn is_metered(&mut self) -> wasmtime::Result<bool> {
        self.check_net()?;
        Ok(false)
    }

    async fn is_online(&mut self) -> wasmtime::Result<bool> {
        self.check_net()?;
        Ok(self.ports.net.is_online())
    }
}
