use std::sync::Arc;

use bw_core::plugin::PluginId;
use bw_core::ports::{ClockPort, MAX_KV_KEY_BYTES, MAX_KV_VALUE_BYTES, NetEnvPort, PluginStatePort};
use wasmtime::UpdateDeadline;
use wasmtime::component::ResourceTable;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use super::epoch::{Epoch, EpochTicker};
use super::limiter::Limiter;
use super::wasi::{self, Output};
use crate::activity::{Activities, CallRecord};
use crate::broker::Broker;
use crate::logs::{CallLog, Level, PluginLogs};

#[derive(Clone)]
pub struct HostPorts {
    pub state: Arc<dyn PluginStatePort>,
    pub clock: Arc<dyn ClockPort>,
    pub net: Arc<dyn NetEnvPort>,
    pub logs: Arc<PluginLogs>,
    pub activity: Arc<Activities>,
    pub ticker: Arc<dyn EpochTicker>,
}

/// The component model's own handle tables are held to the same count.
pub const MAX_RESOURCES: usize = 1024;
/// The largest argument a call needs, a `kv.set` at its limits; a call
/// passing more traps before the host copies any of it.
pub const MAX_IMPORT_ARGUMENT_BYTES: usize = MAX_KV_KEY_BYTES + MAX_KV_VALUE_BYTES;
pub const FUEL_PER_HOST_CALL: u64 = 1_000;

pub struct Sandbox {
    pub plugin: PluginId,
    pub broker: Broker,
    /// Bytes of linear memory and tables together.
    pub memory: u64,
    pub epoch: Epoch,
}

pub struct HostState {
    pub(super) plugin: PluginId,
    pub(super) broker: Broker,
    pub(super) ports: HostPorts,
    pub(super) limiter: Limiter,
    pub(super) log: CallLog,
    /// Fuel the call's host work cost and not yet taken off its store.
    pub(super) charged: u64,
    /// Still set at the next call means the last one was dropped part way
    /// and the guest was cut off where it stood.
    is_in_call: bool,
    epoch: Epoch,
    yielded_at: u64,
    output: Output,
    wasi: WasiCtx,
    table: ResourceTable,
}

impl HostState {
    pub fn new(sandbox: Sandbox, ports: HostPorts) -> Self {
        let output = Output::default();
        let mut table = ResourceTable::new();
        table.set_max_capacity(MAX_RESOURCES);
        Self {
            log: CallLog::new(Arc::clone(&ports.logs), sandbox.plugin.clone(), "lifecycle"),
            wasi: wasi::context(&ports.clock, &output),
            plugin: sandbox.plugin,
            broker: sandbox.broker,
            ports,
            limiter: Limiter::new(sandbox.memory),
            charged: 0,
            is_in_call: false,
            yielded_at: sandbox.epoch.ticks(),
            epoch: sandbox.epoch,
            output,
            table,
        }
    }

    pub(super) fn begin_call(&mut self, source: &str) {
        self.log = CallLog::new(Arc::clone(&self.ports.logs), self.plugin.clone(), source);
        self.charged = 0;
        self.is_in_call = true;
        self.yielded_at = self.epoch.ticks();
    }

    pub(super) fn end_call(&mut self) {
        self.is_in_call = false;
    }

    pub(super) fn is_in_call(&self) -> bool {
        self.is_in_call
    }

    /// Yields with a deadline already passed at resume, so the guest's next
    /// check looks again for ticks that landed while it was suspended.
    pub(super) fn at_epoch_deadline(&mut self) -> UpdateDeadline {
        let ticks = self.epoch.ticks();
        if ticks == self.yielded_at {
            return UpdateDeadline::Continue(1);
        }
        self.yielded_at = ticks;
        UpdateDeadline::Yield(0)
    }

    pub(super) fn charge(&mut self, bytes: usize) {
        self.charge_fuel(u64::try_from(bytes).unwrap_or(u64::MAX));
    }

    pub(super) fn charge_fuel(&mut self, fuel: u64) {
        self.charged = self.charged.saturating_add(fuel);
    }

    pub(super) fn write_log(&mut self, level: Level, message: &str) {
        let at = self.ports.clock.wall();
        self.log.write(at, level, message);
    }

    pub(super) fn record_call(&mut self, is_fault: bool) {
        let call = CallRecord {
            at: self.ports.clock.now(),
            memory: self.limiter.used(),
            is_fault,
        };
        self.ports.activity.record(&self.plugin, call);
    }

    pub(super) fn count_fault(&self) {
        self.ports.activity.fault(&self.plugin, self.ports.clock.now());
    }

    pub(super) fn is_crash_looping(&self) -> bool {
        self.ports
            .activity
            .is_crash_looping(&self.plugin, self.ports.clock.now())
    }

    pub(super) fn drain_output(&mut self) {
        let bytes = self.output.drain();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            self.write_log(Level::Info, line);
        }
    }
}

impl WasiView for HostState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}
