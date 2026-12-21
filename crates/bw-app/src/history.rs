//! Whether any download was ever added, so clients can tell a first run
//! from a history the user cleared (FEATURES §5 "Empty states").

use bw_core::ports::StateWrite;

use crate::{AppError, Engine};

/// Stored with the first job ever added; never removed.
const STARTED_SETTING: &str = "history.started";

/// The write that marks the history as started.
pub(crate) fn started() -> StateWrite {
    StateWrite::PutSetting {
        key: STARTED_SETTING.to_owned(),
        value: "true".to_owned(),
    }
}

impl Engine {
    /// A job was ever added, whether or not any is left. A store from
    /// before this was recorded counts as started while it holds a job.
    pub async fn has_had_jobs(&self) -> Result<bool, AppError> {
        let state = &self.core.shared.jobs.state;
        if state.setting(STARTED_SETTING).await?.is_some() {
            return Ok(true);
        }
        Ok(!state.jobs(None).await?.is_empty())
    }
}
