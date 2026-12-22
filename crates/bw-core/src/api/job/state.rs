//! Job states and pause reasons as clients see them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use crate::job::PauseReason as PausedReason;
use crate::job::State;

/// A job's state on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Starting,
    Resolving,
    Active,
    Waiting,
    Verifying,
    PostProcessing,
    Complete,
    Failed,
    Paused,
}

impl JobState {
    /// The wire name, as in `job.state`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Starting => "starting",
            Self::Resolving => "resolving",
            Self::Active => "active",
            Self::Waiting => "waiting",
            Self::Verifying => "verifying",
            Self::PostProcessing => "post_processing",
            Self::Complete => "complete",
            Self::Failed => "failed",
            Self::Paused => "paused",
        }
    }
}

impl From<State> for JobState {
    fn from(state: State) -> Self {
        match state {
            State::Queued => Self::Queued,
            State::Starting => Self::Starting,
            State::Resolving => Self::Resolving,
            State::Active => Self::Active,
            State::Waiting => Self::Waiting,
            State::Verifying => Self::Verifying,
            State::PostProcessing { .. } => Self::PostProcessing,
            State::Complete => Self::Complete,
            State::Failed(_) => Self::Failed,
            State::Paused { .. } => Self::Paused,
        }
    }
}
