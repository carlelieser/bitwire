use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::State;

/// A job's state without its details; `job.state` on the wire.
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

    /// The store keeps the same ranks in `state_rank`.
    pub fn from_rank(rank: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.rank() == rank)
    }

    pub const COUNT: usize = Self::ALL.len();

    const ALL: [Self; 10] = [
        Self::Queued,
        Self::Starting,
        Self::Resolving,
        Self::Active,
        Self::Waiting,
        Self::Verifying,
        Self::PostProcessing,
        Self::Complete,
        Self::Failed,
        Self::Paused,
    ];

    pub fn rank(self) -> u8 {
        match self {
            Self::Queued => 0,
            Self::Starting => 1,
            Self::Resolving => 2,
            Self::Active => 3,
            Self::Waiting => 4,
            Self::Paused => 5,
            Self::Verifying => 6,
            Self::PostProcessing => 7,
            Self::Failed => 8,
            Self::Complete => 9,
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
