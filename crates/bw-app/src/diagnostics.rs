//! `engine.diagnostics` (FEATURES F-7.3): what the engine knows of itself
//! for a diagnostics file, built from typed fields only, so nothing of a
//! job, no path, and no text a person typed can get in (ARCHITECTURE
//! §12.2).

use std::time::Duration;

use bw_core::api::counts::StateCount;
use bw_core::api::diagnostics::{DiagnosticsCounts, DiagnosticsResult, EngineFacts, PluginFacts};
use bw_core::api::plugin::{PluginStatus, PluginView};

use crate::{AppError, Engine};

impl Engine {
    /// The engine's report, with its `version` and the store's
    /// `schema_version`, which the process that runs it knows.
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
            plugins: plugin_facts(shared.plugins.list().await?),
            warnings,
            warnings_dropped,
        })
    }

    /// How long the engine has run, on its clock.
    fn uptime(&self) -> Duration {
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

/// Each plugin's id, version, and whether it is on, by id.
fn plugin_facts(plugins: Vec<PluginView>) -> Vec<PluginFacts> {
    let mut facts: Vec<PluginFacts> = plugins
        .into_iter()
        .map(|plugin| PluginFacts {
            is_enabled: plugin.status == PluginStatus::Enabled,
            id: plugin.id,
            version: plugin.version,
        })
        .collect();
    facts.sort_by(|first, second| first.id.cmp(&second.id));
    facts
}

fn as_count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}
