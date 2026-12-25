//! Whether any download was ever added, so clients can tell a first run
//! from a history the user cleared.

use bw_core::ports::StateWrite;

use crate::{AppError, Engine};

/// Never removed.
const STARTED_SETTING: &str = "history.started";

pub(crate) fn started() -> StateWrite {
    StateWrite::PutSetting {
        key: STARTED_SETTING.to_owned(),
        value: "true".to_owned(),
    }
}

impl Engine {
    /// A store without the marker counts as started while it holds a job.
    pub async fn has_had_jobs(&self) -> Result<bool, AppError> {
        let state = &self.core.shared.jobs.state;
        if state.setting(STARTED_SETTING).await?.is_some() {
            return Ok(true);
        }
        Ok(!state.jobs(None).await?.is_empty())
    }
}
