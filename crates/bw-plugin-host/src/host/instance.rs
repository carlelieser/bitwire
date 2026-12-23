//! A running instance of a resolver plugin: its own store, started with
//! `lifecycle.init`, called through the guards of [`super::call`].

use std::sync::Arc;
use std::time::Duration;

use bw_core::plugin::{Capability, PluginId};
use bw_core::ports::ClockPort;
use wasmtime::Store;

use super::bindings::ResolverPlugin;
use super::bindings::bitwire::plugin::types::PluginError;
use super::bindings::exports::bitwire::plugin::resolver::{Resolution, ResolveRequest};
use super::call::{self, Outcome, Slot};
use super::fault::{Fault, FaultKind};
use super::state::HostState;
use super::{Compiled, PluginHost, timeout};
use crate::broker::Broker;

/// Lifecycle calls (PLUGINS §3.2): 10 s, at most 60 s.
const LIFECYCLE_TIMEOUT: (Duration, Duration) = (Duration::from_secs(10), Duration::from_secs(60));
/// `lifecycle.shutdown` on disable or exit (PLUGINS §8).
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
/// `lifecycle.on-uninstall` (PLUGINS §8).
const UNINSTALL_TIMEOUT: Duration = Duration::from_secs(10);
/// `resolve` (PLUGINS §3.2): 10 s, at most 60 s.
const RESOLVE_TIMEOUT: (Duration, Duration) = (Duration::from_secs(10), Duration::from_secs(60));

/// Who the instance runs as: the plugin, the user's grants, its settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSetup {
    pub id: PluginId,
    pub grants: Vec<Capability>,
    /// The settings object passed to `lifecycle.init`, as JSON.
    pub settings: String,
}

pub struct ResolverInstance {
    slot: Slot,
    bindings: ResolverPlugin,
    clock: Arc<dyn ClockPort>,
    fuel: u64,
    timeouts: [Duration; 2],
}

impl ResolverInstance {
    /// Instantiates the component and runs `lifecycle.init`; any fault or
    /// refusal leaves no instance behind.
    pub async fn start(host: &PluginHost, compiled: &Compiled, setup: &PluginSetup) -> Result<Self, Fault> {
        let manifest = compiled.manifest();
        let broker = Broker::new(manifest, &setup.grants);
        let state = HostState::new(
            setup.id.clone(),
            broker,
            host.ports().clone(),
            manifest.limits.memory,
        );
        let mut store = Store::new(host.engine(), state);
        store.limiter(|state| &mut state.limiter);
        store
            .fuel_async_yield_interval(Some(host.config().yield_interval))
            .map_err(|error| Fault::new(FaultKind::Instantiate, format!("{error:#}")))?;
        let lifecycle = timeout(manifest, LIFECYCLE_TIMEOUT.0, LIFECYCLE_TIMEOUT.1);
        let clock = Arc::clone(&host.ports().clock);
        let mut slot = Some(store);
        let store = call::prepare(&mut slot, "lifecycle", host.config().fuel_per_call)?;
        let outcome = call::race(clock.as_ref(), lifecycle, compiled.pre.instantiate_async(store)).await;
        let bindings = call::settle(&mut slot, outcome).map_err(Self::not_started)?;
        let mut instance = Self {
            slot,
            bindings,
            clock,
            fuel: host.config().fuel_per_call,
            timeouts: [lifecycle, timeout(manifest, RESOLVE_TIMEOUT.0, RESOLVE_TIMEOUT.1)],
        };
        instance.init(&setup.settings).await?;
        Ok(instance)
    }

    /// A trap while instantiating is the component's start failing.
    fn not_started(fault: Fault) -> Fault {
        match fault.kind {
            FaultKind::Trap => Fault::new(FaultKind::Instantiate, fault.message),
            _ => fault,
        }
    }

    async fn init(&mut self, settings: &str) -> Result<(), Fault> {
        let store = call::prepare(&mut self.slot, "lifecycle", self.fuel)?;
        let call = self
            .bindings
            .bitwire_plugin_lifecycle()
            .call_init(store, settings);
        let outcome = call::race(self.clock.as_ref(), self.timeouts[0], call).await;
        let refused = call::settle(&mut self.slot, outcome)?;
        refused.map_err(|message| {
            self.slot = None;
            Fault::new(FaultKind::InitFailed, message)
        })
    }

    /// Calls `resolver.resolve`. A plugin error is the plugin's answer; a
    /// fault discards the instance.
    pub async fn resolve(
        &mut self,
        request: &ResolveRequest,
    ) -> Result<Result<Resolution, PluginError>, Fault> {
        let store = call::prepare(&mut self.slot, &request.extension, self.fuel)?;
        let call = self
            .bindings
            .bitwire_plugin_resolver()
            .call_resolve(store, request);
        let outcome: Outcome<_> = call::race(self.clock.as_ref(), self.timeouts[1], call).await;
        call::settle(&mut self.slot, outcome)
    }

    /// Calls `lifecycle.shutdown` and drops the instance; 5 s, best effort.
    pub async fn shutdown(mut self) -> Result<(), Fault> {
        let store = call::prepare(&mut self.slot, "lifecycle", self.fuel)?;
        let call = self.bindings.bitwire_plugin_lifecycle().call_shutdown(store);
        let outcome = call::race(self.clock.as_ref(), SHUTDOWN_TIMEOUT, call).await;
        call::settle(&mut self.slot, outcome)
    }

    /// Calls `lifecycle.on-uninstall`, grants still in force, and drops the
    /// instance; 10 s, best effort.
    pub async fn uninstall(mut self) -> Result<(), Fault> {
        let store = call::prepare(&mut self.slot, "lifecycle", self.fuel)?;
        let call = self.bindings.bitwire_plugin_lifecycle().call_on_uninstall(store);
        let outcome = call::race(self.clock.as_ref(), UNINSTALL_TIMEOUT, call).await;
        call::settle(&mut self.slot, outcome)
    }

    /// Whether a fault discarded the instance.
    pub fn is_discarded(&self) -> bool {
        self.slot.is_none()
    }
}
