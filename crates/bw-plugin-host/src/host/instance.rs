//! A running instance of a resolver plugin: its own store, started with
//! `lifecycle.init`, called through the guards of [`super::call`].

use std::sync::Arc;
use std::time::Duration;

use bw_core::plugin::PluginId;
use wasmtime::Store;

use super::bindings::ResolverPlugin;
use super::bindings::bitwire::plugin::types::PluginError;
use super::bindings::exports::bitwire::plugin::resolver::{Resolution, ResolveRequest};
use super::call::{self, Guard, Outcome, Slot};
use super::fault::{Fault, FaultKind};
use super::state::{HostPorts, HostState, MAX_IMPORT_ARGUMENT_BYTES, MAX_RESOURCES, Sandbox};
use super::{Compiled, PluginHost, timeout};
use crate::broker::{Broker, Grants};

/// Lifecycle calls (PLUGINS §3.2): 10 s, at most 60 s.
const LIFECYCLE_TIMEOUT: (Duration, Duration) = (Duration::from_secs(10), Duration::from_secs(60));
/// `lifecycle.shutdown` on disable or exit (PLUGINS §8).
pub(crate) const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
/// `lifecycle.on-uninstall` (PLUGINS §8).
const UNINSTALL_TIMEOUT: Duration = Duration::from_secs(10);
/// `resolve` (PLUGINS §3.2): 10 s, at most 60 s.
const RESOLVE_TIMEOUT: (Duration, Duration) = (Duration::from_secs(10), Duration::from_secs(60));

/// Who the instance runs as: the plugin, the user's grants, its settings.
#[derive(Clone, Debug)]
pub struct PluginSetup {
    pub id: PluginId,
    /// Shared with the plugin's other instances; a revoke reaches them all.
    pub grants: Grants,
    /// The settings object passed to `lifecycle.init`, as JSON.
    pub settings: String,
}

pub struct ResolverInstance {
    slot: Slot,
    bindings: ResolverPlugin,
    guard: Guard,
    fuel: u64,
    timeouts: [Duration; 2],
}

impl ResolverInstance {
    /// Instantiates the component and runs `lifecycle.init`; any fault or
    /// refusal leaves no instance behind.
    pub async fn start(host: &PluginHost, compiled: &Compiled, setup: &PluginSetup) -> Result<Self, Fault> {
        let store = Self::store(host, Self::sandbox(host, compiled, setup), host.ports().clone())?;
        let mut instance = Self::instantiate(host, compiled, store).await?;
        instance.init(&setup.settings).await?;
        Ok(instance)
    }

    /// Instantiates the component as plugin `id` under every guard, calls
    /// none of its exports, and drops it. Wasmtime checks the types of a
    /// component's exports only when it is instantiated, so installing
    /// checks a package this way before anything is stored. Instantiating
    /// runs the core modules' start functions, so they run with nothing
    /// granted, and what they log or count goes to a log and counters of
    /// the check's own.
    pub async fn check(host: &PluginHost, compiled: &Compiled, id: &PluginId) -> Result<(), Fault> {
        let setup = PluginSetup {
            id: id.clone(),
            grants: Grants::new(&[]),
            settings: String::new(),
        };
        let ports = HostPorts {
            logs: Arc::default(),
            activity: Arc::default(),
            ..host.ports().clone()
        };
        let store = Self::store(host, Self::sandbox(host, compiled, &setup), ports)?;
        Self::instantiate(host, compiled, store).await.map(drop)
    }

    /// Instantiates the component into `store` under every guard.
    async fn instantiate(
        host: &PluginHost,
        compiled: &Compiled,
        store: Store<HostState>,
    ) -> Result<Self, Fault> {
        let manifest = compiled.manifest();
        let lifecycle = timeout(manifest, LIFECYCLE_TIMEOUT.0, LIFECYCLE_TIMEOUT.1);
        let guard = Guard::new(Arc::clone(&host.ports().clock), host.ticker().clone());
        let mut slot = Some(store);
        let store = call::prepare(&mut slot, "lifecycle", host.config().fuel_per_call)?;
        let outcome = guard.race(lifecycle, compiled.pre.instantiate_async(store)).await;
        let bindings = call::settle(&mut slot, outcome).map_err(Self::not_started)?;
        Ok(Self {
            slot,
            bindings,
            guard,
            fuel: host.config().fuel_per_call,
            timeouts: [lifecycle, timeout(manifest, RESOLVE_TIMEOUT.0, RESOLVE_TIMEOUT.1)],
        })
    }

    /// Who an instance of `compiled` runs as under `setup`.
    fn sandbox(host: &PluginHost, compiled: &Compiled, setup: &PluginSetup) -> Sandbox {
        let manifest = compiled.manifest();
        Sandbox {
            plugin: setup.id.clone(),
            broker: Broker::new(manifest, &setup.grants),
            memory: manifest.limits.memory,
            epoch: host.ticker().epoch().clone(),
        }
    }

    /// A store for one instance on `ports`, with its limits and guards in
    /// place.
    fn store(host: &PluginHost, sandbox: Sandbox, ports: HostPorts) -> Result<Store<HostState>, Fault> {
        let mut store = Store::new(host.engine(), HostState::new(sandbox, ports));
        store.limiter(|state| &mut state.limiter);
        store.set_hostcall_fuel(MAX_IMPORT_ARGUMENT_BYTES);
        store.set_max_component_handles(MAX_RESOURCES);
        store.call_hook(call::charge_host_work);
        store.epoch_deadline_callback(|mut state| Ok(state.data_mut().at_epoch_deadline()));
        store
            .fuel_async_yield_interval(Some(host.config().yield_interval))
            .map_err(|error| Fault::new(FaultKind::Instantiate, format!("{error:#}")))?;
        Ok(store)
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
        let outcome = self.guard.race(self.timeouts[0], call).await;
        let refused = call::settle(&mut self.slot, outcome)?;
        refused.map_err(|message| {
            if let Some(store) = self.slot.take() {
                store.data().count_fault();
            }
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
        let outcome: Outcome<_> = self.guard.race(self.timeouts[1], call).await;
        call::settle(&mut self.slot, outcome)
    }

    /// Calls `lifecycle.shutdown` and drops the instance; 5 s, best effort.
    pub async fn shutdown(mut self) -> Result<(), Fault> {
        let store = call::prepare(&mut self.slot, "lifecycle", self.fuel)?;
        let call = self.bindings.bitwire_plugin_lifecycle().call_shutdown(store);
        let outcome = self.guard.race(SHUTDOWN_TIMEOUT, call).await;
        call::settle(&mut self.slot, outcome)
    }

    /// Calls `lifecycle.on-uninstall`, grants still in force, and drops the
    /// instance; 10 s, best effort.
    pub async fn uninstall(mut self) -> Result<(), Fault> {
        let store = call::prepare(&mut self.slot, "lifecycle", self.fuel)?;
        let call = self.bindings.bitwire_plugin_lifecycle().call_on_uninstall(store);
        let outcome = self.guard.race(UNINSTALL_TIMEOUT, call).await;
        call::settle(&mut self.slot, outcome)
    }

    /// Whether a fault, or a call dropped before it settled, discarded
    /// the instance.
    pub fn is_discarded(&self) -> bool {
        !call::is_runnable(&self.slot)
    }
}
