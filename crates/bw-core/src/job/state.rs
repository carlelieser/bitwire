use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::JobErrorKind;

/// Why a job is paused. Resume scopes match on it, so `engine.resumeAll`
/// never resumes a job the user paused individually.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "PausedReason")]
pub enum PauseReason {
    /// `job.pause`.
    User,
    /// `engine.pauseAll`.
    All,
    /// `queue.pause`.
    Queue,
    DiskFull,
    AdapterDisabled,
    /// A plugin returned `needs-input`; `job.answer` resumes the job.
    InputRequired,
}

impl PauseReason {
    pub const ALL: [Self; 6] = [
        Self::User,
        Self::All,
        Self::Queue,
        Self::DiskFull,
        Self::AdapterDisabled,
        Self::InputRequired,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::All => "all",
            Self::Queue => "queue",
            Self::DiskFull => "disk_full",
            Self::AdapterDisabled => "adapter_disabled",
            Self::InputRequired => "input_required",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StepIndex(pub u16);

impl StepIndex {
    pub const FIRST: Self = Self(0);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Failure {
    pub kind: JobErrorKind,
    pub failed_step: Option<StepIndex>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Queued,
    Starting,
    Resolving,
    Active,
    Waiting,
    Verifying,
    PostProcessing {
        step: StepIndex,
    },
    Complete,
    Failed(Failure),
    Paused {
        reason: PauseReason,
        resume_step: Option<StepIndex>,
    },
}

impl State {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Complete | Self::Failed(_))
    }
}
