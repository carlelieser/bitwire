//! What one plugin instance's store holds: its WASI context, its
//! resources, its limits, and what its imports reach through the broker.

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

/// The ports the host imports reach; the engine passes its own.
#[derive(Clone)]
pub struct HostPorts {
    pub state: Arc<dyn PluginStatePort>,
    pub clock: Arc<dyn ClockPort>,
    pub net: Arc<dyn NetEnvPort>,
    pub logs: Arc<PluginLogs>,
    pub activity: Arc<Activities>,
    /// What moves the epoch during calls: [`super::ThreadTicker`] in the
    /// engine, a manual ticker in tests.
    pub ticker: Arc<dyn EpochTicker>,
}

/// Resources a store's WASI and host imports may hold at once (streams,
/// pollables, processes); one more is refused. The component model's own
/// handle tables are held to the same count.
pub const MAX_RESOURCES: usize = 1024;
/// The most bytes one import call may lift out of the guest's memory
/// (its strings and lists together): the largest argument a call needs,
/// a `kv.set` of a key and a value at their limits. A call passing more
/// traps before the host copies any of it.
pub const MAX_IMPORT_ARGUMENT_BYTES: usize = MAX_KV_KEY_BYTES + MAX_KV_VALUE_BYTES;
/// Fuel each host import costs on top of what the guest spent calling it.
pub const FUEL_PER_HOST_CALL: u64 = 1_000;

/// Who an instance runs as and what its store may hold.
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
    /// Fuel the call's host work cost so far, charged against its budget.
    pub(super) charged: u64,
    /// Set while a call runs: still set at the next call, the last one
    /// was dropped part way and the guest was cut off where it stood.
    is_in_call: bool,
    epoch: Epoch,
    /// The epoch's tick count when the guest last yielded.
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

    /// Starts a call to `source`: its log lines and host work count afresh.
    pub(super) fn begin_call(&mut self, source: &str) {
        self.log = CallLog::new(Arc::clone(&self.ports.logs), self.plugin.clone(), source);
        self.charged = 0;
        self.is_in_call = true;
        self.yielded_at = self.epoch.ticks();
    }

    /// Ends the call [`Self::begin_call`] started, however it ended.
    pub(super) fn end_call(&mut self) {
        self.is_in_call = false;
    }

    /// Whether a call began and never ended.
    pub(super) fn is_in_call(&self) -> bool {
        self.is_in_call
    }

    /// At an epoch deadline: yields once per tick since the last yield,
    /// with a deadline that has passed at resume, so the guest's first
    /// check after it looks again; with no new tick, runs to the next.
    pub(super) fn at_epoch_deadline(&mut self) -> UpdateDeadline {
        let ticks = self.epoch.ticks();
        if ticks == self.yielded_at {
            return UpdateDeadline::Continue(1);
        }
        self.yielded_at = ticks;
        UpdateDeadline::Yield(0)
    }

    /// Charges host work on `bytes` against the call's fuel, a unit a byte.
    pub(super) fn charge(&mut self, bytes: usize) {
        self.charge_fuel(u64::try_from(bytes).unwrap_or(u64::MAX));
    }

    /// Charges `fuel` units of host work against the call's fuel.
    pub(super) fn charge_fuel(&mut self, fuel: u64) {
        self.charged = self.charged.saturating_add(fuel);
    }

    /// Writes one line to the plugin log through the call's bounds.
    pub(super) fn write_log(&mut self, level: Level, message: &str) {
        let at = self.ports.clock.wall();
        self.log.write(at, level, message);
    }

    /// Counts a finished call, faulted or not, in the plugin's activity.
    pub(super) fn record_call(&mut self, is_fault: bool) {
        let call = CallRecord {
            at: self.ports.clock.now(),
            memory: self.limiter.used(),
            is_fault,
        };
        self.ports.activity.record(&self.plugin, call);
    }

    /// Counts the call that just ended as a fault after all.
    pub(super) fn count_fault(&self) {
        self.ports.activity.fault(&self.plugin, self.ports.clock.now());
    }

    /// Whether the plugin faulted too often to be called again.
    pub(super) fn is_crash_looping(&self) -> bool {
        self.ports
            .activity
            .is_crash_looping(&self.plugin, self.ports.clock.now())
    }

    /// Moves what the guest printed into the log, one line per line.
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
