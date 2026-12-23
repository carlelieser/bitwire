//! What each plugin did since the engine started, for `plugin.logs`:
//! calls, recent faults, and the most memory it held.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bw_core::plugin::PluginId;

/// Faults count for this long (PLUGINS §7.5).
pub const FAULT_WINDOW: Duration = Duration::from_secs(10 * 60);
/// Fault times kept per plugin; older ones are forgotten.
const FAULTS_KEPT: usize = 64;

/// One finished call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallRecord {
    pub at: Instant,
    /// Bytes of linear memory the instance holds.
    pub memory: u64,
    pub is_fault: bool,
}

/// A plugin's counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub calls: u64,
    /// Faults within [`FAULT_WINDOW`].
    pub faults: u64,
    pub peak_memory_bytes: u64,
}

#[derive(Debug, Default)]
struct Activity {
    calls: u64,
    faults: VecDeque<Instant>,
    peak_memory_bytes: u64,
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
            if activity.faults.len() == FAULTS_KEPT {
                activity.faults.pop_front();
            }
            activity.faults.push_back(call.at);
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
