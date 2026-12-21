//! Download limits (F-2.4): the engine's, kept as `limits.download`, and
//! each queue's, kept with the queue. Both apply to running transfers at
//! once.

use std::sync::Arc;

use bw_core::api::settings::SettingsPatch;
use bw_core::bandwidth::RATES;
use bw_core::units::format_rate;

use crate::bandwidth::Bandwidth;
use crate::engine::Shared;
use crate::jobs::Jobs;
use crate::settings::LiveSettings;
use crate::{AppError, Engine};

impl Engine {
    /// Sets the engine's download limit in bytes per second, `None` for
    /// unlimited, as `settings.patch` sets `limits.download`; refused while
    /// a variable or flag fixes that key.
    pub async fn set_download_limit(&self, limit: Option<u64>) -> Result<Option<u64>, AppError> {
        let limit = limit.map(checked_limit).transpose()?;
        let patch = SettingsPatch {
            download_limit: Some(limit.map(format_rate)),
            ..SettingsPatch::default()
        };
        self.patch_settings(&patch).await?;
        Ok(self.core.shared.settings.get().download_limit)
    }
}

/// The limiter, with the engine's limit and every queue's in effect.
pub(crate) async fn limiter(jobs: &Jobs, settings: &LiveSettings) -> Result<Arc<Bandwidth>, AppError> {
    let bandwidth = Bandwidth::new(Arc::clone(&jobs.clock));
    bandwidth.set_global(settings.get().download_limit);
    for queue in jobs.state.queues().await? {
        bandwidth.set_queue(queue.id, queue.download_limit);
    }
    Ok(Arc::new(bandwidth))
}

/// Puts the engine's limit from the settings in effect into the limiter.
pub(crate) fn sync(shared: &Shared) {
    let limit = shared.settings.get().download_limit;
    shared.bandwidth.set_global(limit);
}

pub(crate) fn checked_limit(limit: u64) -> Result<u64, AppError> {
    if RATES.contains(&limit) {
        return Ok(limit);
    }
    Err(AppError::InvalidInput(format!(
        "a speed limit of {limit} bytes per second is outside 1KB to 100GB per second"
    )))
}
