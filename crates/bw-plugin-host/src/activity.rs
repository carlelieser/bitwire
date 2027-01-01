use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bw_core::plugin::PluginId;

pub const FAULT_WINDOW: Duration = Duration::from_secs(10 * 60);
/// No call reaches a plugin turned off this way until it is enabled.
pub const CRASH_LOOP_FAULTS: u64 = 5;
const FAULTS_KEPT: usize = 64;
/// Faults in the last 24 h are reported by `engine.diagnostics` (issue #506).
/// This ring is in memory only: no fault survives a restart, and it is not
/// cleared when a plugin is re-enabled. It keeps at most this many faults,
/// so a count can under-report if a plugin faults more often than that.
pub const FAULT_WINDOW_24H: Duration = Duration::from_secs(24 * 60 * 60);
const FAULTS_KEPT_24H: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallRecord {
    pub at: Instant,
    pub memory: u64,
    pub is_fault: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub calls: u64,
    pub faults: u64,
    pub peak_memory_bytes: u64,
}

#[derive(Debug, Default)]
struct Activity {
    calls: u64,
    faults: VecDeque<Instant>,
    faults_24h: VecDeque<Instant>,
    peak_memory_bytes: u64,
}

impl Activity {
    fn fault(&mut self, at: Instant) {
        if self.faults.len() == FAULTS_KEPT {
            self.faults.pop_front();
        }
        self.faults.push_back(at);
        if self.faults_24h.len() == FAULTS_KEPT_24H {
            self.faults_24h.pop_front();
        }
        self.faults_24h.push_back(at);
    }
}

#[derive(Debug, Default)]
pub struct Activities {
    by_plugin: Mutex<BTreeMap<PluginId, Activity>>,
}

impl Activities {
    pub fn record(&self, plugin: &PluginId, call: CallRecord) {
        let mut by_plugin = self.by_plugin.lock().expect("plugin activity lock");
        let activity = by_plugin.entry(plugin.clone()).or_default();
        activity.calls = activity.calls.saturating_add(1);
        activity.peak_memory_bytes = activity.peak_memory_bytes.max(call.memory);
        if call.is_fault {
            activity.fault(call.at);
        }
    }

    pub fn fault(&self, plugin: &PluginId, at: Instant) {
        let mut by_plugin = self.by_plugin.lock().expect("plugin activity lock");
        by_plugin.entry(plugin.clone()).or_default().fault(at);
    }

    pub fn is_crash_looping(&self, plugin: &PluginId, now: Instant) -> bool {
        self.summary(plugin, now).faults >= CRASH_LOOP_FAULTS
    }

    pub fn forgive(&self, plugin: &PluginId) {
        let mut by_plugin = self.by_plugin.lock().expect("plugin activity lock");
        if let Some(activity) = by_plugin.get_mut(plugin) {
            activity.faults.clear();
        }
    }

    pub fn summary(&self, plugin: &PluginId, now: Instant) -> Summary {
        let by_plugin = self.by_plugin.lock().expect("plugin activity lock");
        let Some(activity) = by_plugin.get(plugin) else {
            return Summary::default();
        };
        let recent = activity
            .faults
            .iter()
            .filter(|at| now.saturating_duration_since(**at) < FAULT_WINDOW)
            .count();
        Summary {
            calls: activity.calls,
            faults: u64::try_from(recent).unwrap_or(u64::MAX),
            peak_memory_bytes: activity.peak_memory_bytes,
        }
    }

    /// Fault counts in the last 24 h, by plugin, omitting plugins with
    /// none. The 24 h ring is not cleared by `forgive`.
    pub fn fault_counts_24h(&self, now: Instant) -> Vec<(PluginId, u64)> {
        let by_plugin = self.by_plugin.lock().expect("plugin activity lock");
        by_plugin
            .iter()
            .filter_map(|(id, activity)| {
                let count = activity
                    .faults_24h
                    .iter()
                    .filter(|at| now.saturating_duration_since(**at) < FAULT_WINDOW_24H)
                    .count();
                (count > 0).then(|| (id.clone(), u64::try_from(count).unwrap_or(u64::MAX)))
            })
            .collect()
    }

    pub fn clear(&self, plugin: &PluginId) {
        let mut by_plugin = self.by_plugin.lock().expect("plugin activity lock");
        by_plugin.remove(plugin);
    }
}
