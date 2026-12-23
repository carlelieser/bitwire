//! What one plugin instance's store holds: its WASI context, its
//! resources, its limits, and what its imports reach through the broker.

use std::sync::Arc;

use bw_core::plugin::PluginId;
use bw_core::ports::{ClockPort, NetEnvPort, PluginStatePort};
use wasmtime::component::ResourceTable;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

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
}

pub struct HostState {
    pub(super) plugin: PluginId,
    pub(super) broker: Broker,
    pub(super) ports: HostPorts,
    pub(super) limiter: Limiter,
    pub(super) log: CallLog,
    output: Output,
    wasi: WasiCtx,
    table: ResourceTable,
}

impl HostState {
    pub fn new(plugin: PluginId, broker: Broker, ports: HostPorts, memory: u64) -> Self {
        let output = Output::default();
        Self {
            log: CallLog::new(plugin.clone(), "lifecycle"),
            wasi: wasi::context(&ports.clock, &output),
            plugin,
            broker,
            ports,
            limiter: Limiter::new(memory),
            output,
            table: ResourceTable::new(),
        }
    }

    /// Starts a call to `source`: its log lines count afresh.
    pub(super) fn begin_call(&mut self, source: &str) {
        self.log = CallLog::new(self.plugin.clone(), source);
    }

    /// Writes one line to the plugin log through the call's bounds.
    pub(super) fn write_log(&mut self, level: Level, message: &str) {
        let at = self.ports.clock.wall();
        self.log.write(&self.ports.logs, (at, level), message);
    }

    /// Counts a finished call, faulted or not, in the plugin's activity.
    pub(super) fn end_call(&mut self, is_fault: bool) {
        let call = CallRecord {
            at: self.ports.clock.now(),
            memory: self.limiter.used(),
            is_fault,
        };
        self.ports.activity.record(&self.plugin, call);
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
