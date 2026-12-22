//! Download limits (F-2.4): the engine's, kept as `limits.download`, and
//! each queue's, kept with the queue. Both apply to running transfers at
//! once.

use std::sync::Arc;

use bw_core::api::settings::SettingsPatch;
use bw_core::limit_rules::{LimitField, checked_rate};
use bw_core::ports::DomainEvent;
use bw_core::units::format_rate;

use crate::bandwidth::Bandwidth;
use crate::engine::Shared;
use crate::jobs::Jobs;
use crate::settings::LiveSettings;
use crate::{AppError, Engine};

impl Engine {
    /// The engine's download limit in effect, in bytes per second; `None`
    /// is unlimited.
    pub fn download_limit(&self) -> Option<u64> {
        self.core.shared.settings.get().download_limit
    }

    /// Sets the engine's download limit in bytes per second, `None` for
    /// unlimited, as `settings.patch` sets `limits.download`; refused while
    /// a variable or flag fixes that key.
    pub async fn set_download_limit(&self, limit: Option<u64>) -> Result<Option<u64>, AppError> {
        let limit = limit
            .map(|limit| checked_rate(limit, LimitField::Download))
            .transpose()?;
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

/// Puts the engine's limit from the settings in effect into the limiter,
/// and tells clients when it is not `before`.
pub(crate) fn sync(shared: &Shared, before: Option<u64>) {
    let limit = shared.settings.get().download_limit;
    shared.bandwidth.set_global(limit);
    if limit != before {
        shared.jobs.events.publish(DomainEvent::LimitsChanged);
    }
}
