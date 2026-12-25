use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bw_core::plugin::PluginId;

pub const FAULT_WINDOW: Duration = Duration::from_secs(10 * 60);
/// No call reaches a plugin turned off this way until it is enabled.
pub const CRASH_LOOP_FAULTS: u64 = 5;
const FAULTS_KEPT: usize = 64;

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
    peak_memory_bytes: u64,
}

impl Activity {
    fn fault(&mut self, at: Instant) {
        if self.faults.len() == FAULTS_KEPT {
            self.faults.pop_front();
        }
        self.faults.push_back(at);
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

    pub fn clear(&self, plugin: &PluginId) {
        let mut by_plugin = self.by_plugin.lock().expect("plugin activity lock");
        by_plugin.remove(plugin);
    }
}
