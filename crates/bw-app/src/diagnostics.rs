//! Built from typed fields only, so nothing of a job, no path, and no text a
//! person typed can get in.

use std::time::Duration;

use bw_core::api::counts::StateCount;
use bw_core::api::diagnostics::{DiagnosticsCounts, DiagnosticsResult, EngineFacts, PluginFacts};
use bw_core::api::plugin::{PluginStatus, PluginView};

use crate::{AppError, Engine};

impl Engine {
    pub async fn diagnostics(
        &self,
        version: String,
        schema_version: u32,
    ) -> Result<DiagnosticsResult, AppError> {
        let shared = &self.core.shared;
        let (warnings, warnings_dropped) = self.core.warnings.recent();
        Ok(DiagnosticsResult {
            engine: EngineFacts {
                version,
                schema_version,
                uptime_seconds: self.uptime().as_secs(),
            },
            counts: self.diagnostics_counts().await?,
            changed_settings: shared.settings.changed(),
            plugins: plugin_facts(
                shared.plugins.list().await?,
                shared.plugins.fault_counts_last_24_hours().await?,
            ),
            warnings,
            warnings_dropped,
        })
    }

    pub fn uptime(&self) -> Duration {
        let now = self.core.shared.jobs.clock.now();
        now.saturating_duration_since(self.core.started)
    }

    async fn diagnostics_counts(&self) -> Result<DiagnosticsCounts, AppError> {
        let state = &self.core.shared.jobs.state;
        let jobs = state.job_counts().await?;
        let queues = state.queues().await?.len();
        let categories = &self.core.shared.settings.get().categories;
        let defined = categories.builtin.len() + categories.user.len();
        let by_state = jobs
            .states
            .iter()
            .map(|&(state, count)| StateCount { state, count });
        Ok(DiagnosticsCounts {
            by_state: by_state.collect(),
            queues: as_count(queues),
            categories: as_count(defined),
        })
    }
}

fn plugin_facts(
    plugins: Vec<PluginView>,
    fault_counts: Vec<(bw_core::plugin::PluginId, u64)>,
) -> Vec<PluginFacts> {
    let faults: std::collections::HashMap<&str, u64> = fault_counts
        .iter()
        .map(|(id, count)| (id.as_str(), *count))
        .collect();
    let mut facts: Vec<PluginFacts> = plugins
        .into_iter()
        .map(|plugin| {
            let faults_last_24_hours = faults.get(plugin.id.as_str()).copied().unwrap_or(0);
            PluginFacts {
                is_enabled: plugin.status == PluginStatus::Enabled,
                id: plugin.id,
                version: plugin.version,
                faults_last_24_hours,
            }
        })
        .collect();
    facts.sort_by(|first, second| first.id.cmp(&second.id));
    facts
}

fn as_count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}
